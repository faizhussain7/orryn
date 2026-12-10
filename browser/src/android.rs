use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use dpi::PhysicalSize;
use jni::JNIEnv;
use jni::JavaVM;
use jni::objects::{GlobalRef, JObject, JString, JValue};
use jni::sys::{jboolean, jfloat, jint};
use ndk::native_window::NativeWindow;
use raw_window_handle::{AndroidNdkWindowHandle, DisplayHandle, RawWindowHandle, WindowHandle};
use servo::{EventLoopWaker, Key, Modifiers, NamedKey, TouchEventType, WindowRenderingContext};

use crate::browser::{Browser, Host, Setup};

struct Session {
    browser: Rc<Browser>,
    native: Option<NativeWindow>,
}

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct Java {
    vm: std::sync::Arc<JavaVM>,
    activity: GlobalRef,
}

impl Java {
    fn call(&self, method: &str, signature: &str, argument: Option<Argument>) {
        let Ok(mut env) = self.vm.attach_current_thread() else {
            return;
        };
        let result = match argument {
            None => env.call_method(&self.activity, method, signature, &[]),
            Some(Argument::Flag(flag)) => env.call_method(
                &self.activity,
                method,
                signature,
                &[JValue::Bool(u8::from(flag))],
            ),
            Some(Argument::Text(text)) => env.new_string(text).and_then(|text| {
                env.call_method(&self.activity, method, signature, &[JValue::Object(&text)])
            }),
        };
        if result.is_err() {
            let _ = env.exception_clear();
        }
    }
}

enum Argument<'a> {
    Flag(bool),
    Text(&'a str),
}

impl Host for Java {
    fn redraw(&self) {
        self.call("redraw", "()V", None);
    }

    fn title(&self, _: &str) {}

    fn keyboard(&self, visible: bool) {
        self.call("keyboard", "(Z)V", Some(Argument::Flag(visible)));
    }

    fn external(&self, url: &str) {
        self.call(
            "external",
            "(Ljava/lang/String;)V",
            Some(Argument::Text(url)),
        );
    }

    fn share(&self, url: &str) {
        self.call("share", "(Ljava/lang/String;)V", Some(Argument::Text(url)));
    }

    fn copy(&self, text: &str) {
        self.call("copy", "(Ljava/lang/String;)V", Some(Argument::Text(text)));
    }

    fn paste(&self) -> String {
        let Ok(mut env) = self.vm.attach_current_thread() else {
            return String::new();
        };
        let text = env
            .call_method(&self.activity, "paste", "()Ljava/lang/String;", &[])
            .and_then(|value| value.l())
            .and_then(|value| env.get_string(&JString::from(value)).map(Into::into));
        text.unwrap_or_else(|_| {
            let _ = env.exception_clear();
            String::new()
        })
    }

    fn fullscreen(&self, on: bool) {
        self.call("fullscreen", "(Z)V", Some(Argument::Flag(on)));
    }

    fn private_window(&self) {
        self.call("privateWindow", "()V", None);
    }

    fn close(&self) {
        self.call("quit", "()V", None);
    }
}

impl EventLoopWaker for Java {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }

    fn wake(&self) {
        self.call("wake", "()V", None);
    }
}

fn browser() -> Option<Rc<Browser>> {
    SESSION.with(|session| session.borrow().as_ref().map(|s| s.browser.clone()))
}

fn text(env: &mut JNIEnv, value: &JString) -> String {
    env.get_string(value).map(Into::into).unwrap_or_default()
}

fn native_window(env: &JNIEnv, surface: &JObject) -> Option<NativeWindow> {
    unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast()) }
}

fn window_handle(native: &NativeWindow) -> WindowHandle<'_> {
    let handle = AndroidNdkWindowHandle::new(native.ptr().cast());
    unsafe { WindowHandle::borrow_raw(RawWindowHandle::AndroidNdk(handle)) }
}

fn size(width: jint, height: jint) -> PhysicalSize<u32> {
    PhysicalSize::new(width.max(1) as u32, height.max(1) as u32)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeStart(
    mut env: JNIEnv,
    activity: JObject,
    surface: JObject,
    width: jint,
    height: jint,
    density: jfloat,
    url: JString,
    data: JString,
    dark: jboolean,
    private: jboolean,
) {
    if browser().is_some() {
        return;
    }
    let url = text(&mut env, &url);
    let data = PathBuf::from(text(&mut env, &data));
    let (Ok(vm), Ok(activity)) = (env.get_java_vm(), env.new_global_ref(activity)) else {
        return;
    };
    let java = Java {
        vm: std::sync::Arc::new(vm),
        activity,
    };
    let Some(native) = native_window(&env, &surface) else {
        java.close();
        return;
    };
    let context = WindowRenderingContext::new(
        DisplayHandle::android(),
        window_handle(&native),
        size(width, height),
    );
    let Ok(context) = context else {
        java.close();
        return;
    };
    let browser = Browser::new(Setup {
        window: Rc::new(context),
        size: size(width, height),
        scale: density,
        dark: dark != 0,
        data: &data,
        url: &url,
        waker: Box::new(java.clone()),
        host: Rc::new(java),
        private: private != 0,
    });
    SESSION.with(|session| {
        *session.borrow_mut() = Some(Session {
            browser,
            native: Some(native),
        });
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeSurface(
    env: JNIEnv,
    _: JObject,
    surface: JObject,
    width: jint,
    height: jint,
    density: jfloat,
) {
    let Some(browser) = browser() else {
        return;
    };
    let gone = SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.native.is_none()));
    if gone {
        let Some(native) = native_window(&env, &surface) else {
            return;
        };
        let attached = browser
            .window()
            .set_window(window_handle(&native), size(width, height));
        if attached.is_ok() {
            SESSION.with(|session| {
                if let Some(session) = session.borrow_mut().as_mut() {
                    session.native = Some(native);
                }
            });
        }
    }
    browser.resize(size(width, height), density);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeSurfaceGone(
    _: JNIEnv,
    _: JObject,
) {
    let Some(browser) = browser() else {
        return;
    };
    let _ = browser.window().take_window();
    let native = SESSION.with(|s| s.borrow_mut().as_mut().and_then(|s| s.native.take()));
    drop(native);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeSpin(_: JNIEnv, _: JObject) {
    if let Some(browser) = browser() {
        browser.spin();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativePaint(_: JNIEnv, _: JObject) {
    let ready = SESSION.with(|s| s.borrow().as_ref().is_some_and(|s| s.native.is_some()));
    if ready && let Some(browser) = browser() {
        browser.paint();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeTouch(
    _: JNIEnv,
    _: JObject,
    action: jint,
    id: jint,
    x: jfloat,
    y: jfloat,
) {
    let kind = match action {
        0 => TouchEventType::Down,
        1 => TouchEventType::Move,
        2 => TouchEventType::Up,
        _ => TouchEventType::Cancel,
    };
    if let Some(browser) = browser() {
        browser.touch(kind, id, x, y);
        browser.spin();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeLongPress(
    _: JNIEnv,
    _: JObject,
    x: jfloat,
    y: jfloat,
) {
    if let Some(browser) = browser() {
        browser.long_press(x, y);
        browser.spin();
    }
}

fn press(browser: &Browser, key: Key) {
    browser.key(key.clone(), true, Modifiers::empty(), false);
    browser.key(key, false, Modifiers::empty(), false);
    browser.spin();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeText(
    mut env: JNIEnv,
    _: JObject,
    value: JString,
) {
    let value = text(&mut env, &value);
    if let Some(browser) = browser() {
        for c in value.chars() {
            let key = match c {
                '\n' => Key::Named(NamedKey::Enter),
                c => Key::Character(c.to_string()),
            };
            press(&browser, key);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeKey(
    _: JNIEnv,
    _: JObject,
    code: jint,
) {
    let key = match code {
        19 => NamedKey::ArrowUp,
        20 => NamedKey::ArrowDown,
        21 => NamedKey::ArrowLeft,
        22 => NamedKey::ArrowRight,
        61 => NamedKey::Tab,
        66 => NamedKey::Enter,
        67 => NamedKey::Backspace,
        112 => NamedKey::Delete,
        _ => return,
    };
    if let Some(browser) = browser() {
        press(&browser, Key::Named(key));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeBack(
    _: JNIEnv,
    _: JObject,
) -> jboolean {
    jboolean::from(browser().is_some_and(|browser| browser.back()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeOpen(
    mut env: JNIEnv,
    _: JObject,
    url: JString,
) {
    let url = text(&mut env, &url);
    if let Some(browser) = browser() {
        browser.open_address(&url);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_BrowserActivity_nativeStop(_: JNIEnv, _: JObject) {
    let session = SESSION.with(|session| session.borrow_mut().take());
    if let Some(session) = session {
        session.browser.shutdown();
    }
}
