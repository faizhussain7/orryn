use std::collections::BTreeMap;
use std::io::{BufReader, Read};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use url::Url;

use super::wire::{self, Can, Era, MODERN, OLDER};
use super::{Fault, Link};
use crate::net::Failure;

const LARGEST: u64 = 12 * 1024 * 1024;
const HOPS: usize = 3;
const LONGEST: Duration = Duration::from_secs(300);
const OWN: [&str; 7] =
    ["accept", "content-type", "content-length", "host", "mcp-protocol-version", "mcp-session-id", "mcp-method"];

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder(10, 60).redirects(0).build());

pub struct Http {
    url: String,
    headers: BTreeMap<String, String>,
    pass: Option<String>,
    version: &'static str,
    session: Option<String>,
    can: Can,
    next: AtomicU64,
}

struct Reply {
    message: Value,
    session: Option<String>,
}

impl Http {
    pub fn open(
        url: &str,
        headers: &BTreeMap<String, String>,
        pass: Option<String>,
        stop: &AtomicBool,
    ) -> Result<Self, Fault> {
        let mut link = Self {
            url: url.to_string(),
            headers: headers.clone(),
            pass,
            version: MODERN,
            session: None,
            can: Can::default(),
            next: AtomicU64::new(1),
        };
        let discovered = link.ask("server/discover", json!({}), &[], stop);
        let can = discovered.as_ref().map(Can::new).unwrap_or_default();
        if let Era::Modern = wire::era(discovered)? {
            link.can = can;
            return Ok(link);
        }
        link.version = OLDER[0];
        let id = link.id();
        let reply = link.post(&wire::hello(id), Some(id), &[], stop).map_err(|fault| match fault {
            Fault::Http(400 | 404 | 405 | 406 | 415) => Fault::Said(
                "No MCP service answered at this link. Check it with the service. Newer links often end in /mcp".into(),
            ),
            fault => fault,
        })?;
        let welcome = wire::result(&reply.message)?;
        link.version = wire::agreed(&welcome)?;
        link.can = Can::older(&welcome);
        link.session = reply.session;
        link.post(&wire::notice("notifications/initialized", json!({})), None, &[], stop)?;
        Ok(link)
    }

    fn id(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    fn post(
        &self,
        body: &Value,
        id: Option<u64>,
        extra: &[(String, String)],
        stop: &AtomicBool,
    ) -> Result<Reply, Fault> {
        let mut at = self.url.clone();
        let mut answer = self.send(&at, body, extra)?;
        for _ in 0..HOPS {
            if !(300..400).contains(&answer.status()) {
                break;
            }
            let to = Url::parse(&at).ok().zip(answer.header("location")).and_then(|(at, to)| Some((at.join(to).ok()?, at)));
            match to {
                Some((to, from)) if [307, 308].contains(&answer.status()) && to.origin() == from.origin() => at = to.into(),
                to => {
                    let to = to.map(|(to, _)| to.to_string()).unwrap_or_default();
                    return Err(Fault::Said(format!("This link has moved. Use the new one: {}", wire::plain(&to, 200))));
                }
            }
            answer = self.send(&at, body, extra)?;
        }
        let session = answer.header("mcp-session-id").map(str::to_string);
        let Some(id) = id else {
            return Ok(Reply { message: Value::Null, session });
        };
        let streams = answer.content_type() == "text/event-stream";
        let reader = BufReader::new(answer.into_reader().take(LARGEST));
        let message = if streams { self.follow(reader, id, stop)? } else { whole(reader, id)? };
        Ok(Reply { message, session })
    }

    fn send(&self, url: &str, body: &Value, extra: &[(String, String)]) -> Result<ureq::Response, Fault> {
        let mut call = AGENT
            .post(url)
            .set("Accept", "application/json, text/event-stream")
            .set("Content-Type", "application/json");
        for (name, value) in &self.headers {
            if !OWN.contains(&name.to_ascii_lowercase().as_str()) {
                call = call.set(name, value);
            }
        }
        if let Some(pass) = &self.pass {
            call = call.set("Authorization", &format!("Bearer {pass}"));
        }
        if self.version != OLDER[3] && body["method"] != "initialize" {
            call = call.set("MCP-Protocol-Version", self.version);
        }
        if self.version == MODERN {
            call = call.set("Mcp-Method", body["method"].as_str().unwrap_or_default());
            let about = if body["method"] == "resources/read" { "uri" } else { "name" };
            if let Some(name) = body["params"][about].as_str() {
                call = call.set("Mcp-Name", &wire::header_value(name));
            }
            for (name, value) in extra {
                call = call.set(name, value);
            }
        }
        if let Some(session) = &self.session {
            call = call.set("Mcp-Session-Id", session);
        }
        match call.send_string(&body.to_string()) {
            Ok(answer) => Ok(answer),
            Err(ureq::Error::Status(code, answer)) => Err(self.refused(code, answer)),
            Err(error) => Err(Fault::Said(Failure::from(error).to_string())),
        }
    }

    fn follow(&self, from: impl std::io::BufRead, id: u64, stop: &AtomicBool) -> Result<Value, Fault> {
        let start = Instant::now();
        let mut found = None;
        let read = wire::events(from, |data| {
            if let Ok(message) = serde_json::from_str::<Value>(data) {
                if wire::answers(&message, id) {
                    found = Some(message);
                } else if let Some(reply) = wire::reply_to(&message) {
                    let _ = self.post(&reply, None, &[], stop);
                }
            }
            found.is_none() && !stop.load(Ordering::Relaxed) && start.elapsed() < LONGEST
        });
        match found {
            Some(message) => Ok(message),
            None if stop.load(Ordering::Relaxed) => Err(Fault::Stopped),
            None if read.is_err() || start.elapsed() >= LONGEST => {
                Err(Fault::Said("The service took too long to answer".into()))
            }
            None => Err(Fault::Said("The service ended the connection before it answered".into())),
        }
    }

    fn refused(&self, code: u16, answer: ureq::Response) -> Fault {
        let challenge = answer.header("www-authenticate").map(wire::challenge).unwrap_or_default();
        match code {
            401 => return Fault::SignIn(challenge),
            403 if challenge.error == "insufficient_scope" => return Fault::SignIn(challenge),
            404 if self.session.is_some() => return Fault::Gone,
            429 | 500.. => {
                let failure = if code == 429 { Failure::Busy } else { Failure::Server(code) };
                if self.version != MODERN || code == 429 {
                    return Fault::Said(failure.to_string());
                }
            }
            _ => {}
        }
        let mut body = String::new();
        let _ = answer.into_reader().take(64 * 1024).read_to_string(&mut body);
        match serde_json::from_str::<Value>(&body).map(|message| wire::result(&message)) {
            Ok(Err(fault)) => fault,
            _ => Fault::Http(code),
        }
    }
}

fn whole(mut from: impl Read, id: u64) -> Result<Value, Fault> {
    let mut body = String::new();
    from.read_to_string(&mut body).map_err(|_| Fault::Said(crate::net::LOST.into()))?;
    let message = serde_json::from_str::<Value>(&body)
        .map_err(|_| Fault::Said("This link answers, but not as an MCP service".into()))?;
    match message {
        Value::Array(all) => all.into_iter().find(|one| wire::answers(one, id)),
        one => Some(one),
    }
    .ok_or_else(|| Fault::Said("The service did not answer the question".into()))
}

impl Link for Http {
    fn ask(
        &self,
        method: &str,
        params: Value,
        extra: &[(String, String)],
        stop: &AtomicBool,
    ) -> Result<Value, Fault> {
        let id = self.id();
        let body = wire::request(id, method, params, self.version);
        wire::result(&self.post(&body, Some(id), extra, stop)?.message)
    }

    fn mirrors(&self) -> bool {
        self.version == MODERN
    }

    fn can(&self) -> Can {
        self.can
    }
}
