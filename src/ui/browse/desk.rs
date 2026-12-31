use std::sync::mpsc::Sender;
use std::time::Duration;

use rune::{NativeView, Tx};
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{NewWindowResponse, PermissionResponse, Rect, WebContext, WebView, WebViewBuilder};

#[cfg(target_os = "macos")]
use super::macos::Native;
#[cfg(target_os = "windows")]
use super::windows::Native;
use crate::browse::host::{Order, orders, put_back};

const LOOK_AGAIN: Duration = Duration::from_millis(80);
const SAFARI: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15";

struct Tab {
    id: u64,
    web: WebView,
    native: Native,
}

#[derive(Default)]
pub struct Desk {
    tabs: Vec<Tab>,
    now: u64,
    context: Option<WebContext>,
    size: [f32; 2],
}

fn bounds([width, height]: [f32; 2]) -> Rect {
    Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(width.max(1.0), height.max(1.0)).into(),
    }
}

impl Desk {
    fn here(&self) -> Option<&Tab> {
        self.tabs.iter().find(|tab| tab.id == self.now)
    }

    pub fn started(&self) -> bool {
        !self.tabs.is_empty()
    }

    #[cfg(target_os = "windows")]
    pub fn resize(&mut self, size: [f32; 2]) {
        self.size = size;
        for tab in &self.tabs {
            let _ = tab.web.set_bounds(bounds(size));
        }
    }

    fn show(&mut self, id: u64) {
        self.now = id;
        for tab in &self.tabs {
            let _ = tab.web.set_visible(tab.id == id);
        }
    }

    fn close(&mut self) {
        self.tabs.clear();
        self.now = 0;
    }

    fn run(&self, part: u64, script: &str, reply: Sender<String>) {
        let Some(tab) = self.here() else {
            return;
        };
        if part > 0 {
            return tab.native.run(&tab.web, part, script, reply);
        }
        let _ = tab.web.evaluate_script_with_callback(script, move |value| {
            let _ = reply.send(value);
        });
    }

    pub fn serve(&mut self, slot: &NativeView, tx: &mut Tx) {
        for order in orders() {
            match order {
                Order::Go(url) => {
                    if let Some(tab) = self.here() {
                        let _ = tab.web.load_url(&url);
                    } else if slot.in_window() {
                        if let Some(tab) = self.start(slot) {
                            let _ = tab.web.load_url(&url);
                            self.tabs.push(tab);
                            self.show(self.now);
                        }
                    } else if crate::browse::view().live {
                        put_back(vec![Order::Go(url)]);
                        tx.wake_after(LOOK_AGAIN);
                    }
                }
                Order::Run(part, script, reply) => self.run(part, &script, reply),
                Order::Parts(script, reply) => {
                    if let Some(tab) = self.here() {
                        tab.native.each(&tab.web, &script, &reply);
                    }
                }
                Order::Touch(touch, reply) => {
                    let done = self.here().is_some_and(|tab| tab.native.touch(&tab.web, &touch));
                    let _ = reply.send(done);
                }
                Order::Tab(id) => self.show(id),
                Order::Drop(id) => self.tabs.retain(|tab| tab.id != id),
                Order::Back => {
                    if let Some(tab) = self.here() {
                        let _ = tab.web.evaluate_script("history.back()");
                    }
                }
                Order::Reload => {
                    if let Some(tab) = self.here() {
                        let _ = tab.web.reload();
                    }
                }
                Order::Close => self.close(),
                Order::Wipe => {
                    self.tabs.clear();
                    self.context = None;
                    let _ = std::fs::remove_dir_all(crate::paths::data_dir().join("explore"));
                }
                Order::Shot(reply) => match self.here() {
                    Some(tab) => tab.native.shot(&tab.web, reply),
                    None => {
                        let _ = reply.send(Vec::new());
                    }
                },
            }
        }
    }

    fn start(&mut self, slot: &NativeView) -> Option<Tab> {
        let context = self
            .context
            .get_or_insert_with(|| WebContext::new(Some(crate::paths::data_dir().join("explore"))));
        let mut view = WebViewBuilder::new_with_web_context(context)
            .with_incognito(!crate::state::shared_state().read().settings.keep_logins)
            .with_bounds(bounds(self.size))
            .with_focused(false)
            .with_accept_first_mouse(true)
            .with_initialization_script_for_main_only(include_str!("../../browse/guard.js"), false)
            .with_permission_handler(|_| PermissionResponse::Deny)
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_download_started_handler(|url, path| crate::browse::downloading(&url, path))
            .with_download_completed_handler(|_, path, ok| crate::browse::downloaded(path, ok))
            .with_navigation_handler(|url| url.starts_with("about:") || crate::reader::is_public(&url));
        if cfg!(target_os = "macos") {
            view = view.with_user_agent(SAFARI);
        }
        let web = view.build_as_child(slot).ok()?;
        let native = Native::watch(&web);
        Some(Tab { id: self.now, web, native })
    }
}
