use std::io::Write;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use url::Url;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_BROWSING_DATA_KINDS, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE, COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, ICoreWebView2_13, ICoreWebView2Profile2,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler,
    WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
use windows::core::{BOOL, HSTRING, Interface, PWSTR, w};
use winit::event_loop::EventLoopProxy;
use winit::window::Theme;
use wry::{WebView, WebViewExtWindows};

use crate::desktop::Signal;
use crate::store::TRACKERS;

const NO_WINDOW: u32 = 0x0800_0000;

pub struct Native {
    proxy: EventLoopProxy<Signal>,
    blocking: Arc<AtomicBool>,
}

fn shortcut(key: u32) -> Option<&'static str> {
    Some(match key {
        0x54 => "t",
        0x57 => "w",
        0x4C => "l",
        0x52 => "r",
        0x44 => "d",
        0x59 => "y",
        0x42 => "b",
        0xBC => ",",
        0xDB => "[",
        0xDD => "]",
        0xBB | 0x6B => "=",
        0xBD | 0x6D => "-",
        0x30 | 0x60 => "0",
        _ => return None,
    })
}

fn tracker(url: &str) -> bool {
    Url::parse(url).ok().is_some_and(|url| {
        url.host_str().is_some_and(|host| {
            TRACKERS.iter().any(|domain| {
                host.strip_suffix(domain)
                    .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
            })
        })
    })
}

impl Native {
    pub fn new(proxy: EventLoopProxy<Signal>) -> Self {
        Self {
            proxy,
            blocking: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn attach(&self, view: &WebView) {
        let controller = view.controller();
        let core = view.webview();
        let environment = view.environment();
        let keys = self.proxy.clone();
        let pressed = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            unsafe {
                let mut kind = Default::default();
                args.KeyEventKind(&mut kind)?;
                let mut key = 0;
                args.VirtualKey(&mut key)?;
                let down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
                if down
                    && GetKeyState(i32::from(VK_CONTROL.0)) < 0
                    && let Some(name) = shortcut(key)
                {
                    args.SetHandled(true)?;
                    let _ = keys.send_event(Signal::Shortcut(name.to_string()));
                }
            }
            Ok(())
        }));
        let full = self.proxy.clone();
        let screen =
            ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                let Some(sender) = sender else {
                    return Ok(());
                };
                let mut on = BOOL::default();
                unsafe { sender.ContainsFullScreenElement(&mut on)? };
                let _ = full.send_event(Signal::Fullscreen(on.as_bool()));
                Ok(())
            }));
        let blocking = self.blocking.clone();
        let requested = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            if !blocking.load(Ordering::Relaxed) {
                return Ok(());
            }
            unsafe {
                let mut context = Default::default();
                args.ResourceContext(&mut context)?;
                if context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT {
                    return Ok(());
                }
                let mut address = PWSTR::null();
                args.Request()?.Uri(&mut address)?;
                if tracker(&take_pwstr(address)) {
                    let refusal =
                        environment.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                    args.SetResponse(&refusal)?;
                }
            }
            Ok(())
        }));
        unsafe {
            let mut token = 0;
            let _ = controller.add_AcceleratorKeyPressed(&pressed, &mut token);
            let _ = core.add_ContainsFullScreenElementChanged(&screen, &mut token);
            let _ = core.AddWebResourceRequestedFilter(
                &HSTRING::from("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
            let _ = core.add_WebResourceRequested(&requested, &mut token);
        }
    }

    pub fn busy(&self, _: &WebView) -> bool {
        true
    }

    pub fn block(&self, _: &WebView, on: bool) {
        self.blocking.store(on, Ordering::Relaxed);
    }

    pub fn clear(&self, view: &WebView, cache: bool) {
        let kinds = if cache {
            COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE.0
        } else {
            COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES.0
                | COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE.0
        };
        let _ = (|| unsafe {
            view.webview()
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile2>()?
                .ClearBrowsingData(COREWEBVIEW2_BROWSING_DATA_KINDS(kinds), None)
        })();
    }

    pub fn theme(&self, view: &WebView, theme: Option<Theme>) {
        let theme = match theme {
            Some(Theme::Light) => wry::Theme::Light,
            Some(Theme::Dark) => wry::Theme::Dark,
            None => wry::Theme::Auto,
        };
        let _ = view.set_theme(theme);
    }
}

pub fn copy(text: &str) {
    let Ok(mut child) = Command::new("clip")
        .stdin(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
    else {
        return;
    };
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(text.as_bytes());
    }
    let _ = child.wait();
}
