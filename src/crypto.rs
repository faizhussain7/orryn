use std::path::Path;
use std::sync::OnceLock;

use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng},
};
use zeroize::{Zeroize, Zeroizing};

use crate::paths;

const KEY_FILE: &str = "vault.key";
const NONCE_LEN: usize = 12;

#[derive(Clone)]
pub struct VaultKey([u8; 32]);

impl Drop for VaultKey {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

trait KeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String>;
    fn save(&self, key: &[u8]) -> Result<(), String>;
}

impl VaultKey {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub fn load_or_create() -> Result<Self, String> {
        if cfg!(test) {
            return Err("tests never open the real vault".into());
        }
        static CACHE: OnceLock<VaultKey> = OnceLock::new();
        if let Some(key) = CACHE.get() {
            return Ok(key.clone());
        }
        let key = resolve_key(
            &paths::data_dir(),
            platform_store(&paths::data_dir()).as_deref(),
        )?;
        Ok(CACHE.get_or_init(|| key).clone())
    }

    #[cfg(target_os = "macos")]
    pub fn hand_over(app: &Path) -> bool {
        Self::load_or_create().is_ok_and(|key| crate::platform::vault::hand_over(app, &key.0))
    }

    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let cipher = ChaCha20Poly1305::new_from_slice(&self.0).map_err(|e| e.to_string())?;
        let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
        let mut out = nonce.to_vec();
        out.extend(
            cipher
                .encrypt(&nonce, plaintext)
                .map_err(|e| e.to_string())?,
        );
        Ok(out)
    }

    pub fn decrypt(&self, blob: &[u8]) -> Result<Vec<u8>, String> {
        if blob.len() <= NONCE_LEN {
            return Err("ciphertext too short".into());
        }
        let (nonce_bytes, ct) = blob.split_at(NONCE_LEN);
        let cipher = ChaCha20Poly1305::new_from_slice(&self.0).map_err(|e| e.to_string())?;
        cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ct)
            .map_err(|e| e.to_string())
    }
}

fn to_key(bytes: &[u8]) -> Result<VaultKey, String> {
    let key: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "corrupt vault key".to_string())?;
    Ok(VaultKey(key))
}

fn resolve_key(dir: &Path, store: Option<&dyn KeyStore>) -> Result<VaultKey, String> {
    let file = dir.join(KEY_FILE);
    let from_file = match std::fs::read(&file) {
        Ok(bytes) => Some(to_key(&Zeroizing::new(bytes))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };

    let Some(store) = store else {
        return match from_file {
            Some(key) => Ok(key),
            None => new_file_key(&file),
        };
    };

    match store.load() {
        Ok(Some(bytes)) => {
            let key = to_key(&bytes)?;
            if from_file.is_some_and(|f| f.0 == key.0) {
                let _ = std::fs::remove_file(&file);
            }
            Ok(key)
        }
        Ok(None) => match from_file {
            Some(key) => {
                if store_and_verify(store, &key) {
                    let _ = std::fs::remove_file(&file);
                }
                Ok(key)
            }
            None => {
                let key = random_key();
                if store_and_verify(store, &key) {
                    Ok(key)
                } else {
                    write_key_file(&file, &key)?;
                    Ok(key)
                }
            }
        },
        Err(err) => from_file.ok_or(err),
    }
}

fn store_and_verify(store: &dyn KeyStore, key: &VaultKey) -> bool {
    store.save(&key.0).is_ok() && matches!(store.load(), Ok(Some(back)) if back[..] == key.0[..])
}

fn random_key() -> VaultKey {
    let generated = ChaCha20Poly1305::generate_key(&mut OsRng);
    VaultKey(generated.into())
}

fn new_file_key(file: &Path) -> Result<VaultKey, String> {
    let key = random_key();
    write_key_file(file, &key)?;
    Ok(key)
}

fn write_key_file(file: &Path, key: &VaultKey) -> Result<(), String> {
    crate::storage::write_atomic(file, &key.0).map_err(|e| e.to_string())
}

#[cfg(target_os = "windows")]
fn platform_store(_dir: &Path) -> Option<Box<dyn KeyStore>> {
    struct Credentials;

    impl Credentials {
        fn entry() -> Result<keyring::Entry, String> {
            keyring::Entry::new("com.mfhapps.orryn", "vault-key").map_err(|e| e.to_string())
        }
    }

    impl KeyStore for Credentials {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            match Self::entry()?.get_secret() {
                Ok(secret) => Ok(Some(Zeroizing::new(secret))),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(format!("Keychain unavailable: {e}")),
            }
        }

        fn save(&self, key: &[u8]) -> Result<(), String> {
            Self::entry()?.set_secret(key).map_err(|e| e.to_string())
        }
    }

    Some(Box::new(Credentials))
}

#[cfg(target_os = "macos")]
fn platform_store(_dir: &Path) -> Option<Box<dyn KeyStore>> {
    use crate::platform::vault::{Keychain, build};
    Some(Box::new(PerBuild { items: Keychain, own: build().map(|build| own_item(&build)) }))
}

#[cfg(any(target_os = "macos", test))]
pub(crate) const SHARED: &str = "vault-key";

#[cfg(any(target_os = "macos", test))]
pub(crate) trait Items {
    fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, String>;
    fn write(&self, name: &str, key: &[u8]) -> Result<(), String>;
    fn names(&self) -> Vec<String>;
    fn forget(&self, name: &str);
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn own_item(build: &str) -> String {
    format!("{SHARED} {build}")
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn keep_for(items: &impl Items, name: &str, key: &[u8]) -> bool {
    match items.read(name) {
        Ok(None) => {
            items.write(name, key).is_ok() && matches!(items.read(name), Ok(Some(back)) if back[..] == *key)
        }
        Ok(Some(kept)) => kept[..] == *key,
        Err(_) => false,
    }
}

#[cfg(any(target_os = "macos", test))]
struct PerBuild<I> {
    items: I,
    own: Option<String>,
}

#[cfg(any(target_os = "macos", test))]
impl<I: Items> KeyStore for PerBuild<I> {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        if let Some(own) = &self.own
            && let Ok(Some(key)) = self.items.read(own)
        {
            for name in self.items.names() {
                if name != *own && name != SHARED {
                    self.items.forget(&name);
                }
            }
            return Ok(Some(key));
        }
        let key = self.items.read(SHARED)?;
        if let (Some(own), Some(key)) = (&self.own, &key) {
            keep_for(&self.items, own, key);
        }
        Ok(key)
    }

    fn save(&self, key: &[u8]) -> Result<(), String> {
        self.items.write(SHARED, key)?;
        if let Some(own) = &self.own {
            keep_for(&self.items, own, key);
        }
        Ok(())
    }
}

#[cfg(target_os = "android")]
fn platform_store(dir: &Path) -> Option<Box<dyn KeyStore>> {
    use crate::platform::keystore;
    struct Keystore(std::path::PathBuf);

    impl KeyStore for Keystore {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            let wrapped = match std::fs::read_to_string(&self.0) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
            let hex = Zeroizing::new(keystore::unwrap(wrapped.trim())?);
            from_hex(&hex).map(|b| Some(Zeroizing::new(b)))
        }

        fn save(&self, key: &[u8]) -> Result<(), String> {
            let wrapped = keystore::wrap(&Zeroizing::new(to_hex(key)))?;
            crate::storage::write_atomic(&self.0, wrapped.as_bytes()).map_err(|e| e.to_string())
        }
    }

    Some(Box::new(Keystore(dir.join("vault.key.wrapped"))))
}

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
fn platform_store(_dir: &Path) -> Option<Box<dyn KeyStore>> {
    None
}

#[cfg(target_os = "android")]
fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(target_os = "android")]
fn from_hex(hex: &str) -> Result<Vec<u8>, String> {
    if !hex.is_ascii() || hex.len() % 2 != 0 {
        return Err("bad hex".into());
    }
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeStore {
        saved: RefCell<Option<Vec<u8>>>,
        broken: bool,
    }

    impl KeyStore for FakeStore {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            if self.broken {
                return Err("locked".into());
            }
            Ok(self.saved.borrow().clone().map(Zeroizing::new))
        }

        fn save(&self, key: &[u8]) -> Result<(), String> {
            if self.broken {
                return Err("locked".into());
            }
            *self.saved.borrow_mut() = Some(key.to_vec());
            Ok(())
        }
    }

    #[test]
    fn round_trips_and_never_reuses_a_nonce() {
        let key = VaultKey::from_bytes([7; 32]);
        let a = key.encrypt(b"secret").unwrap();
        let b = key.encrypt(b"secret").unwrap();
        assert_ne!(a[..NONCE_LEN], b[..NONCE_LEN]);
        assert_eq!(key.decrypt(&a).unwrap(), b"secret");
        assert!(VaultKey::from_bytes([8; 32]).decrypt(&a).is_err());
    }

    #[test]
    fn moves_a_legacy_key_file_into_the_store() {
        let dir = TempDir::new();
        std::fs::write(dir.path().join(KEY_FILE), [3u8; 32]).unwrap();
        let store = FakeStore::default();
        let key = resolve_key(dir.path(), Some(&store)).unwrap();
        assert_eq!(key.0, [3; 32]);
        assert_eq!(store.saved.borrow().as_deref(), Some(&[3u8; 32][..]));
        assert!(!dir.path().join(KEY_FILE).exists());
    }

    #[test]
    fn new_keys_never_touch_disk_when_a_store_works() {
        let dir = TempDir::new();
        let store = FakeStore::default();
        let first = resolve_key(dir.path(), Some(&store)).unwrap();
        let second = resolve_key(dir.path(), Some(&store)).unwrap();
        assert_eq!(first.0, second.0);
        assert!(!dir.path().join(KEY_FILE).exists());
    }

    #[derive(Default)]
    struct Chain {
        items: RefCell<Vec<(String, String, Vec<u8>)>>,
        asked: std::cell::Cell<usize>,
    }

    struct Build<'a>(&'a Chain, &'static str);

    impl Items for Build<'_> {
        fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
            let items = self.0.items.borrow();
            let Some((_, maker, key)) = items.iter().find(|(item, ..)| item == name) else {
                return Ok(None);
            };
            if maker != self.1 {
                self.0.asked.set(self.0.asked.get() + 1);
            }
            Ok(Some(Zeroizing::new(key.clone())))
        }

        fn write(&self, name: &str, key: &[u8]) -> Result<(), String> {
            self.0.items.borrow_mut().push((name.into(), self.1.into(), key.to_vec()));
            Ok(())
        }

        fn names(&self) -> Vec<String> {
            self.0.items.borrow().iter().map(|(name, ..)| name.clone()).collect()
        }

        fn forget(&self, name: &str) {
            self.0.items.borrow_mut().retain(|(item, ..)| item != name);
        }
    }

    fn open(chain: &Chain, build: &'static str) -> [u8; 32] {
        let dir = TempDir::new();
        let store = PerBuild { items: Build(chain, build), own: Some(own_item(build)) };
        resolve_key(dir.path(), Some(&store)).unwrap().0
    }

    #[test]
    fn a_build_is_let_in_once_and_never_asks_again() {
        let chain = Chain::default();
        Build(&chain, "old").write(SHARED, &[5; 32]).unwrap();
        for _ in 0..4 {
            assert_eq!(open(&chain, "new"), [5; 32]);
        }
        assert_eq!(chain.asked.get(), 1);
    }

    #[test]
    fn an_update_that_was_handed_the_key_never_asks() {
        let chain = Chain::default();
        let key = open(&chain, "one");
        assert!(keep_for(&Build(&chain, "two"), &own_item("two"), &key));
        assert_eq!(open(&chain, "one"), key);
        assert!(keep_for(&Build(&chain, "two"), &own_item("two"), &key));
        assert_eq!(open(&chain, "two"), key);
        assert_eq!(chain.asked.get(), 0);
        assert_eq!(Build(&chain, "two").names(), [SHARED.to_string(), own_item("two")]);
    }

    #[test]
    fn a_kept_key_is_never_replaced_by_another() {
        let chain = Chain::default();
        let key = open(&chain, "one");
        assert!(!keep_for(&Build(&chain, "one"), &own_item("one"), &[9; 32]));
        assert_eq!(open(&chain, "one"), key);
    }

    #[test]
    fn a_locked_store_is_an_error_not_a_new_key() {
        let dir = TempDir::new();
        let store = FakeStore {
            broken: true,
            ..Default::default()
        };
        assert!(resolve_key(dir.path(), Some(&store)).is_err());
        assert!(!dir.path().join(KEY_FILE).exists());
    }
}
