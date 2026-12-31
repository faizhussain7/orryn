use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSEvent, NSEventModifierFlags, NSEventType, NSImage};
use objc2_foundation::{NSDictionary, NSError, NSObject, NSObjectProtocol, NSPoint, NSProcessInfo, NSString};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView,
};
use wry::{WebView, WebViewExtMacOS};

use crate::browse::Touch;

const PORT: &str = "orrynPart";
const MOST: usize = 60;
const RETURN: u16 = 36;
const STEPS: u32 = 8;
const HELLO: &str = "(() => {
  const say = back => webkit.messageHandlers.orrynPart.postMessage(back ? 'back' : 'new');
  say(false);
  addEventListener('pageshow', event => event.persisted && say(true));
})()";

#[derive(Default)]
struct Parts {
    last: u64,
    all: Vec<(u64, Retained<WKFrameInfo>)>,
}

type Shared = Rc<RefCell<Parts>>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Shared]
    struct Listener;

    unsafe impl NSObjectProtocol for Listener {}

    unsafe impl WKScriptMessageHandler for Listener {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn heard(&self, _: &WKUserContentController, message: &WKScriptMessage) {
            let words = unsafe { message.body() }.downcast::<NSString>().map(|text| text.to_string());
            let frame = unsafe { message.frameInfo() };
            let mut parts = self.ivars().borrow_mut();
            if unsafe { frame.isMainFrame() } {
                if words.is_ok_and(|words| words == "new") {
                    parts.all.clear();
                }
                return;
            }
            parts.last += 1;
            let id = parts.last;
            parts.all.push((id, frame));
            let extra = parts.all.len().saturating_sub(MOST);
            parts.all.drain(..extra);
        }
    }
);

pub struct Native {
    parts: Shared,
}

impl Native {
    pub fn watch(web: &WebView) -> Self {
        let parts = Shared::default();
        if let Some(main) = MainThreadMarker::new() {
            let listener = Listener::alloc(main).set_ivars(parts.clone());
            let listener: Retained<Listener> = unsafe { msg_send![super(listener), init] };
            let manager = web.manager();
            unsafe {
                let world = WKContentWorld::worldWithName(&NSString::from_str("orryn"), main);
                manager.addScriptMessageHandler_contentWorld_name(
                    ProtocolObject::from_ref(&*listener),
                    &world,
                    &NSString::from_str(PORT),
                );
                manager.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(main),
                    &NSString::from_str(HELLO),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                    &world,
                ));
            }
        }
        Self { parts }
    }

    fn ask(&self, web: &WebView, (id, frame): (u64, &WKFrameInfo), script: &str, reply: impl Fn(String) + 'static) {
        let Some(main) = MainThreadMarker::new() else {
            return;
        };
        let parts = self.parts.clone();
        let done = RcBlock::new(move |value: *mut AnyObject, problem: *mut NSError| {
            if !problem.is_null() {
                parts.borrow_mut().all.retain(|(known, _)| *known != id);
                return;
            }
            if let Some(text) = unsafe { value.as_ref() }.and_then(|value| value.downcast_ref::<NSString>()) {
                reply(text.to_string());
            }
        });
        unsafe {
            web.webview().evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(script),
                Some(frame),
                &WKContentWorld::pageWorld(main),
                Some(&done),
            );
        }
    }

    pub fn run(&self, web: &WebView, part: u64, script: &str, reply: Sender<String>) {
        let frame = self.parts.borrow().all.iter().find(|(id, _)| *id == part).map(|(_, frame)| frame.clone());
        if let Some(frame) = frame {
            self.ask(web, (part, &frame), script, move |text| {
                let _ = reply.send(text);
            });
        }
    }

    pub fn each(&self, web: &WebView, script: &str, reply: &Sender<(u64, String)>) {
        let all = self.parts.borrow().all.clone();
        for (id, frame) in all {
            let reply = reply.clone();
            self.ask(web, (id, &frame), script, move |text| {
                let _ = reply.send((id, text));
            });
        }
    }

    pub fn touch(&self, web: &WebView, touch: &Touch) -> bool {
        let view = web.webview();
        match touch {
            Touch::Click(at) => {
                for kind in [NSEventType::MouseMoved, NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
                    if !mouse(&view, kind, at.x, at.y) {
                        return false;
                    }
                }
                true
            }
            Touch::Move(_) => false,
            Touch::Drag(from, to) => {
                let part = |at: u32| f64::from(at) / f64::from(STEPS);
                mouse(&view, NSEventType::LeftMouseDown, from.x, from.y)
                    && (1..=STEPS).all(|at| {
                        let (x, y) = (from.x + (to.x - from.x) * part(at), from.y + (to.y - from.y) * part(at));
                        mouse(&view, NSEventType::LeftMouseDragged, x, y)
                    })
                    && mouse(&view, NSEventType::LeftMouseUp, to.x, to.y)
            }
            Touch::Enter => [NSEventType::KeyDown, NSEventType::KeyUp].into_iter().all(|kind| enter(&view, kind)),
        }
    }

    pub fn shot(&self, web: &WebView, reply: Sender<Vec<u8>>) {
        let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
            let png = unsafe { image.as_ref() }
                .and_then(|image| {
                    let tiff = image.TIFFRepresentation()?;
                    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
                    let data = unsafe {
                        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
                    }?;
                    Some(data.to_vec())
                })
                .unwrap_or_default();
            let _ = reply.send(png);
        });
        unsafe { web.webview().takeSnapshotWithConfiguration_completionHandler(None, &done) };
    }
}

fn mouse(view: &WKWebView, kind: NSEventType, x: f64, y: f64) -> bool {
    let Some(window) = view.window() else {
        return false;
    };
    let y = if view.isFlipped() { y } else { view.bounds().size.height - y };
    let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
        kind,
        view.convertPoint_toView(NSPoint::new(x, y), None),
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        0,
        isize::from(kind != NSEventType::MouseMoved),
        1.0,
    );
    let Some(event) = event else {
        return false;
    };
    match kind {
        NSEventType::LeftMouseDown => view.mouseDown(&event),
        NSEventType::LeftMouseUp => view.mouseUp(&event),
        NSEventType::LeftMouseDragged => view.mouseDragged(&event),
        _ => view.mouseMoved(&event),
    }
    true
}

fn enter(view: &WKWebView, kind: NSEventType) -> bool {
    let Some(window) = view.window() else {
        return false;
    };
    let key = NSString::from_str("\r");
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags::empty(),
        NSProcessInfo::processInfo().systemUptime(),
        window.windowNumber(),
        None,
        &key,
        &key,
        false,
        RETURN,
    );
    let Some(event) = event else {
        return false;
    };
    if kind == NSEventType::KeyDown { view.keyDown(&event) } else { view.keyUp(&event) }
    true
}
