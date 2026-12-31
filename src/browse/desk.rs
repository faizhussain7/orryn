use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::Value;

use super::Touch;

const PARTS: Duration = Duration::from_millis(1200);

pub enum Order {
    Go(String),
    Run(u64, String, Sender<String>),
    Parts(String, Sender<(u64, String)>),
    Touch(Touch, Sender<bool>),
    Tab(u64),
    Drop(u64),
    Back,
    Reload,
    Close,
    Wipe,
    Shot(Sender<Vec<u8>>),
}

static ORDERS: Mutex<Vec<Order>> = Mutex::new(Vec::new());
pub static PAPER: Mutex<Option<String>> = Mutex::new(None);

pub fn order(order: Order) {
    ORDERS.lock().push(order);
    super::wake();
}

pub fn orders() -> Vec<Order> {
    std::mem::take(&mut *ORDERS.lock())
}

pub fn put_back(mut orders: Vec<Order>) {
    let mut waiting = ORDERS.lock();
    orders.append(&mut waiting);
    *waiting = orders;
}

pub fn go(url: &str) -> Result<(), String> {
    order(Order::Go(url.to_string()));
    Ok(())
}

fn run_in(part: u64, script: String, most: Duration) -> Result<String, String> {
    let (sender, reply) = channel();
    order(Order::Run(part, script, sender));
    reply
        .recv_timeout(most)
        .map_err(|_| "The page did not answer".to_string())
}

pub fn run(script: &str, most: Duration) -> Result<String, String> {
    run_in(0, script.to_string(), most)
}

pub fn ask(part: u64, request: &Value, most: Duration) -> Result<String, String> {
    run_in(part, super::page_script(request), most)
}

pub fn ask_parts(request: &Value) -> Vec<(u64, String)> {
    let (sender, reply) = channel();
    order(Order::Parts(super::page_script(request), sender));
    let end = Instant::now() + PARTS;
    let mut found = Vec::new();
    while let Ok(one) = reply.recv_timeout(end.saturating_duration_since(Instant::now())) {
        found.push(one);
    }
    found
}

pub fn touch(touch: &Touch) -> bool {
    let (sender, reply) = channel();
    order(Order::Touch(*touch, sender));
    reply.recv_timeout(PARTS).unwrap_or(false)
}

pub fn tab(id: u64) {
    order(Order::Tab(id));
}

pub fn drop_tab(id: u64) {
    order(Order::Drop(id));
}

pub fn paper() -> Option<String> {
    PAPER.lock().take()
}

pub fn wipe() {
    order(Order::Wipe);
}

pub fn shot() -> Result<Vec<u8>, String> {
    let (sender, reply) = channel();
    order(Order::Shot(sender));
    let bytes = reply
        .recv_timeout(Duration::from_secs(8))
        .map_err(|_| "The page did not answer".to_string())?;
    if bytes.is_empty() {
        Err("A screenshot could not be taken on this computer".into())
    } else {
        Ok(bytes)
    }
}

pub fn download(_: &str) -> Result<String, String> {
    Err("Downloads are handled by the browser view on this computer".into())
}
