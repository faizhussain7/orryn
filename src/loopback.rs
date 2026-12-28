use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::aead::{OsRng, rand_core::RngCore};
use sha2::{Digest, Sha256};
use url::form_urlencoded;

const PATIENCE: Duration = Duration::from_secs(300);

pub struct Gate {
    listener: TcpListener,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shut {
    Stopped,
    Said(String),
}

impl Gate {
    pub fn open(wanted: u16) -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", wanted))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))
            .map_err(|error| format!("Sign-in could not start: {error}"))?;
        listener.set_nonblocking(true).map_err(|error| error.to_string())?;
        let port = listener.local_addr().map_err(|error| error.to_string())?.port();
        Ok(Self { listener, port })
    }

    pub fn wait<T, E>(
        &self,
        stop: &AtomicBool,
        judge: impl Fn(&str) -> Option<Result<T, E>>,
    ) -> Result<Result<T, E>, Shut> {
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            if stop.load(Ordering::Relaxed) {
                return Err(Shut::Stopped);
            }
            let Ok((visitor, _)) = self.listener.accept() else {
                std::thread::sleep(Duration::from_millis(120));
                continue;
            };
            let Some(asked) = path_of(&visitor) else {
                continue;
            };
            let Some(outcome) = judge(&asked) else {
                respond(&visitor, "404 Not Found", "Nothing here", "");
                continue;
            };
            match &outcome {
                Ok(_) => respond(&visitor, "200 OK", "You are signed in", "Close this page and go back to Orryn."),
                Err(_) => respond(&visitor, "200 OK", "Sign-in was not finished", "Close this page and try again in Orryn."),
            }
            return Ok(outcome);
        }
        Err(Shut::Said("Sign-in was not finished in time. Try again".into()))
    }
}

pub fn secret() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
}

pub fn value(query: &str, key: &str) -> Option<String> {
    form_urlencoded::parse(query.as_bytes()).find(|(name, _)| name == key).map(|(_, value)| value.into_owned())
}

fn path_of(visitor: &TcpStream) -> Option<String> {
    visitor.set_nonblocking(false).ok()?;
    visitor.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let mut line = String::new();
    BufReader::new(visitor.take(16 * 1024)).read_line(&mut line).ok()?;
    line.strip_prefix("GET ")?.split(' ').next().map(str::to_string)
}

fn respond(mut visitor: &TcpStream, status: &str, title: &str, words: &str) {
    let back = if cfg!(target_os = "android") { "<a href=\"orryn://back\">Back to Orryn</a>" } else { "" };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Orryn</title><style>body{{margin:0;min-height:100vh;display:grid;place-content:center;text-align:center;background:#0b0b0c;color:#f2f2f0;font:16px system-ui;padding:24px;box-sizing:border-box}}h1{{font-size:26px;font-weight:500;margin:0 0 8px}}p{{margin:0;color:#b5b5b2}}a{{margin-top:24px;color:#f0b35a}}</style><h1>{title}</h1><p>{words}</p>{back}</html>"
    );
    let _ = write!(
        visitor,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    let _ = visitor.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_that_comes_back_ends_the_wait_and_other_pages_do_not() {
        let gate = Gate::open(0).unwrap();
        let port = gate.port;
        let visits = std::thread::spawn(move || {
            ["/favicon.ico", "/callback?code=yes%21"].map(|path| {
                let mut line = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(line, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                let mut answer = String::new();
                let _ = line.read_to_string(&mut answer);
                answer
            })
        });
        let judged = gate.wait(&AtomicBool::new(false), |asked| {
            Some(Ok::<_, String>(value(asked.strip_prefix("/callback?")?, "code")?))
        });
        assert_eq!(judged, Ok(Ok("yes!".to_string())));
        let [first, second] = visits.join().unwrap();
        assert!(first.starts_with("HTTP/1.1 404") && second.contains("You are signed in"));
    }

    #[test]
    fn a_stopped_sign_in_ends_at_once() {
        let gate = Gate::open(0).unwrap();
        let judged = gate.wait(&AtomicBool::new(true), |_| Some(Ok::<(), ()>(())));
        assert_eq!(judged, Err(Shut::Stopped));
    }
}
