use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use parking_lot::Mutex;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use snow::{Builder, HandshakeState, StatelessTransportState};

const MARK: &[u8; 8] = b"ORRYNLK1";
const HEAD: usize = MARK.len() + 1 + 16;
const MEETING: &str = "Noise_NN_25519_ChaChaPoly_SHA256";
const WORKING: &str = "Noise_NNpsk0_25519_ChaChaPoly_SHA256";
const FRAME: usize = 65_535;
const SEAL: usize = 16;
const PIECE: usize = FRAME - SEAL - 1;
const LARGEST: usize = 48 * 1024 * 1024;
const SMALLEST: usize = 4 * 1024;
const WAITING: usize = 64;
const REACH: Duration = Duration::from_secs(4);
const GREET: Duration = Duration::from_secs(8);
const SEND: Duration = Duration::from_secs(20);

pub type Key = [u8; 32];
pub type Tag = [u8; 16];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Door {
    Meet,
    Work(Tag),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    Away,
    Unknown,
    Lost,
}

pub fn digest(parts: &[&[u8]]) -> [u8; 32] {
    parts.iter().fold(Sha256::new(), |hash, part| hash.chain_update(part)).finalize().into()
}

pub fn tag(key: &Key) -> Tag {
    let mut tag = Tag::default();
    tag.copy_from_slice(&digest(&[b"orryn id", key])[..16]);
    tag
}

pub fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0; N];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .map_err(|_| "This device gave no random numbers".to_string())?;
    Ok(bytes)
}

fn head(door: Door) -> [u8; HEAD] {
    let mut head = [0; HEAD];
    head[..MARK.len()].copy_from_slice(MARK);
    if let Door::Work(tag) = door {
        head[MARK.len()] = 1;
        head[MARK.len() + 1..].copy_from_slice(&tag);
    }
    head
}

fn door(head: &[u8; HEAD]) -> Option<Door> {
    let (mark, rest) = head.split_at(MARK.len());
    if mark != MARK {
        return None;
    }
    match rest[0] {
        0 => Some(Door::Meet),
        1 => Some(Door::Work(rest[1..].try_into().ok()?)),
        _ => None,
    }
}

fn builder<'a>(head: &'a [u8], key: Option<&'a Key>) -> Result<Builder<'a>, snow::Error> {
    let kind = if key.is_some() { WORKING } else { MEETING };
    let builder = Builder::new(kind.parse()?).prologue(head)?;
    match key {
        Some(key) => builder.psk(0, key),
        None => Ok(builder),
    }
}

fn put(mut stream: &TcpStream, bytes: &[u8]) -> std::io::Result<()> {
    let mut frame = Vec::with_capacity(bytes.len() + 2);
    frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    frame.extend_from_slice(bytes);
    stream.write_all(&frame)
}

fn take(mut stream: &TcpStream, into: &mut [u8]) -> std::io::Result<usize> {
    let mut size = [0; 2];
    stream.read_exact(&mut size)?;
    let size = usize::from(u16::from_be_bytes(size));
    if size > into.len() {
        return Err(ErrorKind::InvalidData.into());
    }
    stream.read_exact(&mut into[..size])?;
    Ok(size)
}

impl From<std::io::Error> for Trouble {
    fn from(problem: std::io::Error) -> Self {
        match problem.kind() {
            ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe => {
                Self::Unknown
            }
            _ => Self::Lost,
        }
    }
}

impl From<snow::Error> for Trouble {
    fn from(_: snow::Error) -> Self {
        Self::Unknown
    }
}

fn tell(stream: &TcpStream, noise: &mut HandshakeState) -> Result<(), Trouble> {
    let mut frame = [0; 256];
    let size = noise.write_message(&[], &mut frame)?;
    Ok(put(stream, &frame[..size])?)
}

fn learn(stream: &TcpStream, noise: &mut HandshakeState) -> Result<(), Trouble> {
    let (mut frame, mut words) = ([0; 256], [0; 256]);
    let size = take(stream, &mut frame)?;
    noise.read_message(&frame[..size], &mut words)?;
    Ok(())
}

fn ready(stream: &TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(GREET))?;
    stream.set_write_timeout(Some(SEND))
}

pub struct Line {
    stream: TcpStream,
    cipher: Arc<StatelessTransportState>,
    said: Mutex<u64>,
    heard: Mutex<Receiver<Vec<u8>>>,
    pub hash: [u8; 32],
}

impl Line {
    pub fn call(to: SocketAddr, key: Option<&Key>) -> Result<Self, Trouble> {
        let stream = TcpStream::connect_timeout(&to, REACH).map_err(|_| Trouble::Away)?;
        ready(&stream)?;
        let head = head(key.map_or(Door::Meet, |key| Door::Work(tag(key))));
        (&stream).write_all(&head)?;
        let mut noise = builder(&head, key).and_then(Builder::build_initiator)?;
        tell(&stream, &mut noise)?;
        learn(&stream, &mut noise)?;
        Self::open(stream, noise, key.is_none()).ok_or(Trouble::Lost)
    }

    pub fn answer(stream: TcpStream, find: impl FnOnce(Door) -> Option<Option<Key>>) -> Option<(Self, Door)> {
        ready(&stream).ok()?;
        let mut head = [0; HEAD];
        (&stream).read_exact(&mut head).ok()?;
        let door = door(&head)?;
        let key = find(door)?;
        let mut noise = builder(&head, key.as_ref()).and_then(Builder::build_responder).ok()?;
        learn(&stream, &mut noise).ok()?;
        tell(&stream, &mut noise).ok()?;
        Self::open(stream, noise, key.is_none()).map(|line| (line, door))
    }

    fn open(stream: TcpStream, noise: HandshakeState, meeting: bool) -> Option<Self> {
        let hash = noise.get_handshake_hash().try_into().ok()?;
        let cipher = Arc::new(noise.into_stateless_transport_mode().ok()?);
        stream.set_read_timeout(None).ok()?;
        let (words, heard) = sync_channel(WAITING);
        let (ear, key) = (stream.try_clone().ok()?, cipher.clone());
        let most = if meeting { SMALLEST } else { LARGEST };
        std::thread::Builder::new()
            .name("orryn-link".into())
            .spawn(move || {
                let _ = listen(&ear, &key, most, &words);
                let _ = ear.shutdown(Shutdown::Both);
            })
            .ok()?;
        Some(Self { stream, cipher, said: Mutex::new(0), heard: Mutex::new(heard), hash })
    }

    pub fn say(&self, words: &impl Serialize) -> Result<(), Trouble> {
        let words = serde_json::to_vec(words).map_err(|_| Trouble::Lost)?;
        let mut said = self.said.lock();
        let (mut plain, mut frame) = (Vec::with_capacity(PIECE + 1), vec![0; FRAME]);
        let last = words.len().div_ceil(PIECE).max(1) - 1;
        for at in 0..=last {
            plain.clear();
            plain.push(u8::from(at < last));
            plain.extend_from_slice(&words[at * PIECE..words.len().min((at + 1) * PIECE)]);
            let size = self.cipher.write_message(*said, &plain, &mut frame).map_err(|_| Trouble::Lost)?;
            *said += 1;
            if put(&self.stream, &frame[..size]).is_err() {
                self.close();
                return Err(Trouble::Lost);
            }
        }
        Ok(())
    }

    pub fn hear<T: DeserializeOwned>(&self, wait: Duration) -> Result<Option<T>, Trouble> {
        match self.heard.lock().recv_timeout(wait) {
            Ok(words) => serde_json::from_slice(&words).map(Some).map_err(|_| Trouble::Lost),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(Trouble::Lost),
        }
    }

    pub fn close(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    pub fn finish(&self) {
        let _ = self.stream.shutdown(Shutdown::Write);
        let _ = self.heard.lock().recv_timeout(Duration::from_secs(3));
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.close();
    }
}

fn listen(stream: &TcpStream, cipher: &StatelessTransportState, most: usize, words: &SyncSender<Vec<u8>>) -> Option<()> {
    let (mut frame, mut plain) = (vec![0; FRAME], vec![0; FRAME]);
    let mut whole = Vec::new();
    for turn in 0.. {
        let size = take(stream, &mut frame).ok()?;
        let size = cipher.read_message(turn, &frame[..size], &mut plain).ok()?;
        let (more, piece) = plain[..size].split_first()?;
        if whole.len() + piece.len() > most {
            return None;
        }
        whole.extend_from_slice(piece);
        if *more == 0 {
            words.send(std::mem::take(&mut whole)).ok()?;
        }
    }
    None
}
