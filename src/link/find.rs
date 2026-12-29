use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::{PORT, near, own_address, tidy};

const SMALL: usize = 512;
const EVERY: Duration = Duration::from_millis(600);

static MARK: LazyLock<String> = LazyLock::new(|| uuid::Uuid::new_v4().simple().to_string());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Call {
    Open,
    Known(String),
}

#[derive(Serialize, Deserialize)]
struct Shout {
    orryn: Call,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Reply {
    pub orryn: String,
    pub system: String,
    pub port: u16,
    #[serde(default)]
    mark: String,
}

impl Reply {
    pub fn new(orryn: String, system: &str, port: u16) -> Self {
        Self { orryn, system: system.into(), port, mark: MARK.clone() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub name: String,
    pub system: String,
    pub at: SocketAddr,
}

fn everywhere() -> Vec<SocketAddrV4> {
    let mut places = BTreeSet::from([Ipv4Addr::BROADCAST]);
    if let Some(own) = own_address() {
        let [a, b, c, _] = own.octets();
        places.insert(Ipv4Addr::new(a, b, c, 255));
    }
    places.into_iter().map(|ip| SocketAddrV4::new(ip, PORT)).collect()
}

pub(super) fn ask(call: &Call, places: &[SocketAddrV4], time: Duration, mut each: impl FnMut(Found) -> bool) -> Option<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.set_broadcast(true).ok()?;
    socket.set_read_timeout(Some(Duration::from_millis(150))).ok()?;
    let words = serde_json::to_vec(&Shout { orryn: call.clone() }).ok()?;
    let (start, mut sent) = (Instant::now(), None::<Instant>);
    let mut frame = [0; SMALL];
    while start.elapsed() < time {
        if sent.is_none_or(|at| at.elapsed() >= EVERY) {
            for place in places {
                let _ = socket.send_to(&words, place);
            }
            sent = Some(Instant::now());
        }
        let Ok((size, from)) = socket.recv_from(&mut frame) else { continue };
        let Ok(reply) = serde_json::from_slice::<Reply>(&frame[..size]) else { continue };
        if !near(from.ip()) || reply.mark == *MARK {
            continue;
        }
        let at = SocketAddr::new(from.ip(), reply.port);
        if !each(Found { name: tidy(&reply.orryn), system: tidy(&reply.system), at }) {
            break;
        }
    }
    Some(())
}

pub(super) fn open(time: Duration, each: impl FnMut(Found) -> bool) {
    let _ = ask(&Call::Open, &everywhere(), time, each);
}

pub(super) fn known(id: &str) -> Option<SocketAddr> {
    let mut place = None;
    ask(&Call::Known(id.to_string()), &everywhere(), Duration::from_millis(2_500), |found| {
        place = Some(found.at);
        false
    });
    place
}

pub(super) fn hear(socket: &UdpSocket, answers: impl Fn(&Call) -> Option<Reply>) -> Option<()> {
    let mut frame = [0; SMALL];
    let (size, from) = socket.recv_from(&mut frame).ok()?;
    if !near(from.ip()) {
        return Some(());
    }
    let shout = serde_json::from_slice::<Shout>(&frame[..size]).ok();
    if let Some(reply) = shout.and_then(|shout| answers(&shout.orryn))
        && let Ok(words) = serde_json::to_vec(&reply)
    {
        let _ = socket.send_to(&words, from);
    }
    Some(())
}

pub fn address(text: &str) -> Result<SocketAddr, String> {
    let text = text.trim();
    let wrong = || "Type the address shown on the computer, like 192.168.1.20".to_string();
    let place = match text.parse::<SocketAddrV4>() {
        Ok(place) => place,
        Err(_) => SocketAddrV4::new(text.parse().map_err(|_| wrong())?, PORT),
    };
    if near(IpAddr::V4(*place.ip())) {
        Ok(place.into())
    } else {
        Err("That address is not on your own network".into())
    }
}
