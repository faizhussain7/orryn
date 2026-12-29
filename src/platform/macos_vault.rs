use std::ffi::c_void;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::{NonNull, null_mut};
use std::time::{Duration, Instant};

use objc2_core_foundation::{CFData, CFDictionary, CFRetained, CFType};
use security_framework::item::{ItemClass, ItemSearchOptions, Limit};
use security_framework::os::macos::keychain::SecKeychain;
use zeroize::Zeroizing;

use crate::crypto::{Items, SHARED, keep_for, own_item};

const SERVICE: &str = "com.mfhapps.orryn";
const KEEP: &str = "keep-key";
const PATIENCE: Duration = Duration::from_secs(10);

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecCodeInfoUnique: *const c_void;
    fn SecCodeCopySelf(flags: u32, code: *mut *mut CFType) -> i32;
    fn SecCodeCopySigningInformation(code: *const CFType, flags: u32, about: *mut *mut CFDictionary) -> i32;
}

pub struct Keychain;

impl Keychain {
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())
    }
}

impl Items for Keychain {
    fn read(&self, name: &str) -> Result<Option<Zeroizing<Vec<u8>>>, String> {
        match Self::entry(name)?.get_secret() {
            Ok(secret) => Ok(Some(Zeroizing::new(secret))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("Keychain unavailable: {e}")),
        }
    }

    fn write(&self, name: &str, key: &[u8]) -> Result<(), String> {
        Self::entry(name)?.set_secret(key).map_err(|e| e.to_string())
    }

    fn names(&self) -> Vec<String> {
        ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(SERVICE)
            .load_attributes(true)
            .limit(Limit::All)
            .search()
            .unwrap_or_default()
            .iter()
            .filter_map(|found| found.simplify_dict()?.remove("acct"))
            .collect()
    }

    fn forget(&self, name: &str) {
        if name != SHARED
            && let Ok(entry) = Self::entry(name)
        {
            let _ = entry.delete_credential();
        }
    }
}

pub fn build() -> Option<String> {
    if cfg!(debug_assertions) {
        return None;
    }
    fingerprint()
}

fn fingerprint() -> Option<String> {
    unsafe {
        let mut code = null_mut();
        if SecCodeCopySelf(0, &mut code) != 0 {
            return None;
        }
        let code = CFRetained::from_raw(NonNull::new(code)?);
        let mut about = null_mut();
        if SecCodeCopySigningInformation(&*code, 0, &mut about) != 0 {
            return None;
        }
        let about = CFRetained::from_raw(NonNull::new(about)?);
        let unique = about.value(kSecCodeInfoUnique).cast::<CFData>();
        let unique = unique.as_ref()?;
        Some(unique.to_vec().iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

pub fn command(args: &[String]) -> Option<i32> {
    if args != [KEEP] {
        return None;
    }
    let kept = || -> Option<()> {
        let _silent = SecKeychain::disable_user_interaction().ok()?;
        let mut key = Zeroizing::new([0u8; 32]);
        std::io::stdin().read_exact(&mut key[..]).ok()?;
        keep_for(&Keychain, &own_item(&build()?), &key[..]).then_some(())
    };
    Some(if kept().is_some() { 0 } else { 1 })
}

pub fn hand_over(app: &Path, key: &[u8]) -> bool {
    let child = Command::new(app.join("Contents/MacOS/orryn"))
        .arg(KEEP)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let told = child.stdin.take().is_some_and(|mut to| to.write_all(key).is_ok());
    let started = Instant::now();
    while told && started.elapsed() < PATIENCE {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_program_knows_which_build_it_is() {
        let mine = fingerprint().unwrap();
        assert_eq!(mine.len(), 40, "{mine}");
        let told = Command::new("/usr/bin/codesign").arg("-dvvv").arg(std::env::current_exe().unwrap()).output().unwrap();
        assert!(String::from_utf8_lossy(&told.stderr).contains(&format!("CDHash={mine}")));
    }
}
