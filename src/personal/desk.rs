use parking_lot::Mutex;

static SHOWN: Mutex<Option<String>> = Mutex::new(None);

pub fn show(id: &str) {
    *SHOWN.lock() = Some(id.to_string());
}

pub fn wanted() -> Option<String> {
    SHOWN.lock().take()
}
