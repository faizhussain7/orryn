use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, ICoreWebView2_4, ICoreWebView2Frame, ICoreWebView2Frame2,
    ICoreWebView2Frame7, ICoreWebView2FrameCreatedEventArgs,
};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler, ExecuteScriptCompletedHandler,
    FrameChildFrameCreatedEventHandler, FrameCreatedEventHandler, FrameDestroyedEventHandler,
};
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{IStream, STREAM_SEEK_SET};
use windows::core::{HSTRING, Interface};
use wry::{WebView, WebViewExtWindows};

use crate::browse::Touch;

const MOST: usize = 60;
const STEPS: u32 = 8;
const MOST_BYTES: usize = 40 << 20;

#[derive(Default)]
struct Parts {
    last: u64,
    all: Vec<(u64, ICoreWebView2Frame2)>,
}

type Shared = Rc<RefCell<Parts>>;

fn add(parts: &Shared, args: Option<ICoreWebView2FrameCreatedEventArgs>) {
    let Some(frame) = args.and_then(|args| unsafe { args.Frame() }.ok()) else {
        return;
    };
    let Ok(scripted) = frame.cast::<ICoreWebView2Frame2>() else {
        return;
    };
    let id = {
        let mut parts = parts.borrow_mut();
        parts.last += 1;
        let id = parts.last;
        parts.all.push((id, scripted));
        let extra = parts.all.len().saturating_sub(MOST);
        parts.all.drain(..extra);
        id
    };
    let mut token = 0;
    let gone = parts.clone();
    let destroyed = FrameDestroyedEventHandler::create(Box::new(move |_: Option<ICoreWebView2Frame>, _| {
        gone.borrow_mut().all.retain(|(known, _)| *known != id);
        Ok(())
    }));
    let _ = unsafe { frame.add_Destroyed(&destroyed, &mut token) };
    if let Ok(nested) = frame.cast::<ICoreWebView2Frame7>() {
        let parts = parts.clone();
        let created = FrameChildFrameCreatedEventHandler::create(Box::new(move |_, args| {
            add(&parts, args);
            Ok(())
        }));
        let _ = unsafe { nested.add_FrameCreated(&created, &mut token) };
    }
}

pub struct Native {
    parts: Shared,
}

impl Native {
    pub fn watch(web: &WebView) -> Self {
        let parts = Shared::default();
        if let Ok(view) = web.webview().cast::<ICoreWebView2_4>() {
            let shared = parts.clone();
            let created = FrameCreatedEventHandler::create(Box::new(move |_, args| {
                add(&shared, args);
                Ok(())
            }));
            let mut token = 0;
            let _ = unsafe { view.add_FrameCreated(&created, &mut token) };
        }
        Self { parts }
    }

    pub fn run(&self, _: &WebView, part: u64, script: &str, reply: Sender<String>) {
        let frame = self.parts.borrow().all.iter().find(|(id, _)| *id == part).map(|(_, frame)| frame.clone());
        if let Some(frame) = frame {
            ask(&frame, script, move |text| {
                let _ = reply.send(text);
            });
        }
    }

    pub fn each(&self, _: &WebView, script: &str, reply: &Sender<(u64, String)>) {
        let all = self.parts.borrow().all.clone();
        for (id, frame) in all {
            let reply = reply.clone();
            ask(&frame, script, move |text| {
                let _ = reply.send((id, text));
            });
        }
    }

    pub fn touch(&self, web: &WebView, touch: &Touch) -> bool {
        let mouse = |kind: &str, x: f64, y: f64, held: bool| {
            let pressed = kind != "mouseMoved";
            send(web, "Input.dispatchMouseEvent", &json!({
                "type": kind,
                "x": x,
                "y": y,
                "button": if pressed || held { "left" } else { "none" },
                "buttons": u8::from(held),
                "clickCount": u8::from(pressed),
            }))
        };
        match touch {
            Touch::Click(at) => {
                mouse("mouseMoved", at.x, at.y, false)
                    && mouse("mousePressed", at.x, at.y, true)
                    && mouse("mouseReleased", at.x, at.y, false)
            }
            Touch::Move(at) => mouse("mouseMoved", at.x, at.y, false),
            Touch::Drag(from, to) => {
                let part = |at: u32| f64::from(at) / f64::from(STEPS);
                mouse("mouseMoved", from.x, from.y, false)
                    && mouse("mousePressed", from.x, from.y, true)
                    && (1..=STEPS).all(|at| {
                        let (x, y) = (from.x + (to.x - from.x) * part(at), from.y + (to.y - from.y) * part(at));
                        mouse("mouseMoved", x, y, true)
                    })
                    && mouse("mouseReleased", to.x, to.y, false)
            }
            Touch::Enter => ["keyDown", "keyUp"].into_iter().all(|kind| {
                let text = if kind == "keyDown" { "\r" } else { "" };
                send(web, "Input.dispatchKeyEvent", &json!({
                    "type": kind,
                    "key": "Enter",
                    "code": "Enter",
                    "windowsVirtualKeyCode": 13,
                    "nativeVirtualKeyCode": 13,
                    "text": text,
                    "unmodifiedText": text,
                }))
            }),
        }
    }

    pub fn shot(&self, web: &WebView, reply: Sender<Vec<u8>>) {
        let Ok(stream) = (unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) }) else {
            let _ = reply.send(Vec::new());
            return;
        };
        let picture = stream.clone();
        let done = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            let _ = reply.send(if result.is_ok() { read(&picture) } else { Vec::new() });
            Ok(())
        }));
        let _ = unsafe { web.webview().CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &done) };
    }
}

fn ask(frame: &ICoreWebView2Frame2, script: &str, reply: impl FnOnce(String) + 'static) {
    let done = ExecuteScriptCompletedHandler::create(Box::new(move |result, value| {
        if result.is_ok() && value != "null" {
            reply(value);
        }
        Ok(())
    }));
    let _ = unsafe { frame.ExecuteScript(&HSTRING::from(script), &done) };
}

fn send(web: &WebView, method: &str, what: &Value) -> bool {
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        web.webview().CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(what.to_string()), &done)
    }
    .is_ok()
}

fn read(stream: &IStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    if unsafe { stream.Seek(0, STREAM_SEEK_SET, None) }.is_err() {
        return bytes;
    }
    let mut chunk = vec![0u8; 1 << 16];
    while bytes.len() < MOST_BYTES {
        let mut got = 0;
        let done = unsafe { stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut got)) };
        if done.is_err() || got == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..got as usize]);
    }
    bytes
}
