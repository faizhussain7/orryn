use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use parking_lot::Mutex;

pub enum Order {
    Go(String),
    Run(String, Sender<String>),
    Back,
    Reload,
    Close,
    Wipe,
    Shot(Sender<Vec<u8>>),
}

static ORDERS: Mutex<Vec<Order>> = Mutex::new(Vec::new());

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

pub fn run(script: &str, most: Duration) -> Result<String, String> {
    let (sender, reply) = channel();
    order(Order::Run(script.to_string(), sender));
    reply
        .recv_timeout(most)
        .map_err(|_| "The page did not answer".to_string())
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
