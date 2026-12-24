use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("orryn-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Asked {
    pub path: String,
    headers: BTreeMap<String, String>,
    body: String,
}

impl Asked {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_default()
    }

    pub fn form(&self, key: &str) -> String {
        let all = url::form_urlencoded::parse(self.body.as_bytes());
        all.into_iter().find(|(name, _)| name == key).map(|(_, value)| value.into_owned()).unwrap_or_default()
    }

    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }
}

pub type Told = (u16, Vec<(&'static str, String)>, String);

fn hear(stream: &TcpStream) -> Option<Asked> {
    let mut from = BufReader::new(stream);
    let mut line = String::new();
    from.read_line(&mut line).ok()?;
    let path = line.split(' ').nth(1)?.to_string();
    let mut headers = BTreeMap::new();
    loop {
        line.clear();
        from.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(':') else { break };
        headers.insert(name.to_ascii_lowercase(), value.trim().to_string());
    }
    let long = headers.get("content-length").and_then(|long| long.parse().ok()).unwrap_or(0);
    let mut body = vec![0; long];
    from.read_exact(&mut body).ok()?;
    Some(Asked { path, headers, body: String::from_utf8(body).ok()? })
}

pub fn serve(answer: impl Fn(&str, &Asked) -> Told + Send + 'static) -> String {
    let gate = TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://127.0.0.1:{}", gate.local_addr().unwrap().port());
    let own = home.clone();
    std::thread::spawn(move || {
        for mut stream in gate.incoming().flatten() {
            let Some(asked) = hear(&stream) else { continue };
            let (code, headers, body) = answer(&own, &asked);
            let mut head = format!("HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
            if !headers.iter().any(|(name, _)| *name == "Content-Type") {
                head.push_str("Content-Type: application/json\r\n");
            }
            headers.iter().for_each(|(name, value)| head.push_str(&format!("{name}: {value}\r\n")));
            let _ = stream.write_all(format!("{head}\r\n{body}").as_bytes());
        }
    });
    home
}

pub fn good(asked: &Asked, result: Value) -> Told {
    (200, vec![], json!({ "jsonrpc": "2.0", "id": asked.json()["id"], "result": result }).to_string())
}
