use std::collections::HashMap;
use std::fmt;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

pub const LOST: &str = "Connection lost";

const AGENT: &str = concat!("Orryn/", env!("CARGO_PKG_VERSION"), " (MFH Apps)");

const IDLE: usize = 64;
const IDLE_PER_HOST: usize = 16;
const ADDRESS_AGE: Duration = Duration::from_secs(60);

type Addresses = HashMap<String, (Instant, Vec<SocketAddr>)>;
type Agents = HashMap<(u64, u64), ureq::Agent>;

static ADDRESSES: LazyLock<Mutex<Addresses>> = LazyLock::new(Mutex::default);
static AGENTS: LazyLock<Mutex<Agents>> = LazyLock::new(Mutex::default);

fn resolve(host: &str) -> std::io::Result<Vec<SocketAddr>> {
    if let Some((at, found)) = ADDRESSES.lock().get(host)
        && at.elapsed() < ADDRESS_AGE
    {
        return Ok(found.clone());
    }
    let found: Vec<SocketAddr> = host.to_socket_addrs()?.collect();
    if !found.is_empty() {
        ADDRESSES
            .lock()
            .insert(host.to_string(), (Instant::now(), found.clone()));
    }
    Ok(found)
}

pub fn shared(connect_secs: u64, read_secs: u64) -> ureq::Agent {
    AGENTS
        .lock()
        .entry((connect_secs, read_secs))
        .or_insert_with(|| builder(connect_secs, read_secs).build())
        .clone()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Offline,
    Timeout,
    Secure,
    Busy,
    Server(u16),
    Refused(u16),
}

impl Failure {
    pub fn temporary(self) -> bool {
        matches!(
            self,
            Self::Offline | Self::Timeout | Self::Busy | Self::Server(_)
        )
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Offline => f.write_str("No internet connection"),
            Self::Timeout => f.write_str("The connection timed out"),
            Self::Secure => f.write_str("Secure connection failed. Check the date, VPN or proxy"),
            Self::Busy => f.write_str("The server is busy. Try again in a minute"),
            Self::Server(code) => write!(f, "The server has a problem (HTTP {code})"),
            Self::Refused(code) => write!(f, "The server refused the request (HTTP {code})"),
        }
    }
}

impl From<ureq::Error> for Failure {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::Status(429, _) => Self::Busy,
            ureq::Error::Status(code, _) if code >= 500 => Self::Server(code),
            ureq::Error::Status(code, _) => Self::Refused(code),
            ureq::Error::Transport(transport) => {
                ADDRESSES.lock().clear();
                let text = transport.to_string().to_ascii_lowercase();
                if text.contains("certificate") || text.contains("tls") {
                    Self::Secure
                } else if text.contains("timed out") {
                    Self::Timeout
                } else {
                    Self::Offline
                }
            }
        }
    }
}

pub fn builder(connect_secs: u64, read_secs: u64) -> ureq::AgentBuilder {
    ureq::AgentBuilder::new()
        .user_agent(AGENT)
        .try_proxy_from_env(!cfg!(test))
        .resolver(resolve)
        .max_idle_connections(IDLE)
        .max_idle_connections_per_host(IDLE_PER_HOST)
        .timeout_connect(Duration::from_secs(connect_secs))
        .timeout_read(Duration::from_secs(read_secs))
        .timeout_write(Duration::from_secs(read_secs))
}

pub fn call(request: ureq::Request) -> Result<ureq::Response, Failure> {
    let mut wait = Duration::from_millis(600);
    for _ in 0..2 {
        match request.clone().call() {
            Ok(response) => return Ok(response),
            Err(error) => {
                let failure = Failure::from(error);
                if !failure.temporary() {
                    return Err(failure);
                }
            }
        }
        std::thread::sleep(wait);
        wait *= 3;
    }
    request.call().map_err(Failure::from)
}
