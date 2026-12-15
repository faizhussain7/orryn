use std::cell::RefCell;
use std::io::Write;
use std::process::{Command, Stdio};
use std::rc::Rc;

use block2::RcBlock;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSError, NSSet, NSString};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKWebsiteDataTypeCookies,
    WKWebsiteDataTypeDiskCache, WKWebsiteDataTypeFetchCache, WKWebsiteDataTypeIndexedDBDatabases,
    WKWebsiteDataTypeLocalStorage, WKWebsiteDataTypeMemoryCache,
    WKWebsiteDataTypeServiceWorkerRegistrations, WKWebsiteDataTypeSessionStorage,
};
use serde_json::{Value, json};
use winit::event_loop::EventLoopProxy;
use winit::window::Theme;
use wry::{WebView, WebViewExtMacOS};

use crate::desktop::Signal;
use crate::store::TRACKERS;

const SHORTCUTS: [(&str, &str, Code); 13] = [
    ("t", "New Tab", Code::KeyT),
    ("w", "Close Tab", Code::KeyW),
    ("l", "Open Address", Code::KeyL),
    ("r", "Reload", Code::KeyR),
    ("d", "Bookmark", Code::KeyD),
    ("y", "History", Code::KeyY),
    ("b", "Bookmarks", Code::KeyB),
    (",", "Settings", Code::Comma),
    ("[", "Back", Code::BracketLeft),
    ("]", "Forward", Code::BracketRight),
    ("=", "Zoom In", Code::Equal),
    ("-", "Zoom Out", Code::Minus),
    ("0", "Actual Size", Code::Digit0),
];

pub struct Native {
    rules: Rc<RefCell<Option<Retained<WKContentRuleList>>>>,
    _menu: Menu,
}

impl Native {
    pub fn new(proxy: EventLoopProxy<Signal>) -> Self {
        let rules: Rc<RefCell<Option<Retained<WKContentRuleList>>>> = Rc::default();
        if let Some(mtm) = MainThreadMarker::new()
            && let Some(store) = unsafe { WKContentRuleListStore::defaultStore(mtm) }
        {
            let ready = rules.clone();
            let notify = proxy.clone();
            let done = RcBlock::new(move |list: *mut WKContentRuleList, _: *mut NSError| {
                *ready.borrow_mut() = unsafe { Retained::retain(list) };
                let _ = notify.send_event(Signal::Blocker);
            });
            unsafe {
                store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&NSString::from_str("orryn-trackers")),
                    Some(&NSString::from_str(&filters())),
                    Some(&done),
                );
            }
        }
        Self {
            rules,
            _menu: menu(proxy),
        }
    }

    pub fn attach(&self, _: &WebView) {}

    pub fn busy(&self, view: &WebView) -> bool {
        unsafe { view.webview().isLoading() }
    }

    pub fn block(&self, view: &WebView, on: bool) {
        let manager = view.manager();
        unsafe { manager.removeAllContentRuleLists() };
        if on && let Some(list) = self.rules.borrow().as_ref() {
            unsafe { manager.addContentRuleList(list) };
        }
    }

    pub fn clear(&self, view: &WebView, cache: bool) {
        let kinds: &[&NSString] = unsafe {
            if cache {
                &[
                    WKWebsiteDataTypeDiskCache,
                    WKWebsiteDataTypeMemoryCache,
                    WKWebsiteDataTypeFetchCache,
                ]
            } else {
                &[
                    WKWebsiteDataTypeCookies,
                    WKWebsiteDataTypeLocalStorage,
                    WKWebsiteDataTypeSessionStorage,
                    WKWebsiteDataTypeIndexedDBDatabases,
                    WKWebsiteDataTypeServiceWorkerRegistrations,
                ]
            }
        };
        let set = NSSet::from_slice(kinds);
        let done = RcBlock::new(|| {});
        unsafe {
            view.webview()
                .configuration()
                .websiteDataStore()
                .removeDataOfTypes_modifiedSince_completionHandler(
                    &set,
                    &NSDate::distantPast(),
                    &done,
                );
        }
    }

    pub fn theme(&self, _: &WebView, _: Option<Theme>) {}
}

fn filters() -> String {
    let rules: Vec<Value> = TRACKERS
        .iter()
        .map(|domain| {
            let domain = domain.replace('.', "\\.");
            json!({
                "trigger": {
                    "url-filter": format!("^https?://+([^:/]+\\.)?{domain}[:/]"),
                    "resource-type": ["image", "style-sheet", "script", "font", "raw", "svg-document", "media", "popup"],
                },
                "action": {"type": "block"},
            })
        })
        .collect();
    Value::Array(rules).to_string()
}

fn menu(proxy: EventLoopProxy<Signal>) -> Menu {
    let menu = Menu::new();
    let app = Submenu::with_items(
        "Orryn",
        true,
        &[
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(None),
        ],
    );
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ],
    );
    let browse = Submenu::new("Browse", true);
    for (id, label, code) in SHORTCUTS {
        let keys = Accelerator::new(Some(Modifiers::SUPER), code);
        let _ = browse.append(&MenuItem::with_id(id, label, true, Some(keys)));
    }
    if let (Ok(app), Ok(edit)) = (app, edit) {
        let _ = menu.append_items(&[&app, &edit, &browse]);
    }
    menu.init_for_nsapp();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let _ = proxy.send_event(Signal::Shortcut(event.id.0));
    }));
    menu
}

pub fn copy(text: &str) {
    let Ok(mut child) = Command::new("pbcopy").stdin(Stdio::piped()).spawn() else {
        return;
    };
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(text.as_bytes());
    }
    let _ = child.wait();
}
