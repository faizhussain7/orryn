use std::sync::OnceLock;

use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

struct Listener {
    key: String,
    wake: crate::agent::Wake,
    heard: Vec<(String, String)>,
}

static PAGE: parking_lot::Mutex<Option<Listener>> = parking_lot::Mutex::new(None);

pub fn listen(key: &str, wake: crate::agent::Wake) {
    *PAGE.lock() = Some(Listener {
        key: key.to_string(),
        wake,
        heard: Vec::new(),
    });
}

pub fn heard() -> Vec<(String, String)> {
    PAGE.lock()
        .as_mut()
        .map(|page| std::mem::take(&mut page.heard))
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynBridge_nativePage(
    mut env: JNIEnv,
    _class: JClass,
    message: JString,
) {
    let Ok(message) = env.get_string(&message).map(String::from) else {
        return;
    };
    let wake = {
        let mut page = PAGE.lock();
        let Some(page) = page.as_mut().filter(|page| page.heard.len() < 64) else {
            return;
        };
        page.heard.push((page.key.clone(), message));
        page.wake.clone()
    };
    wake();
}

static HOST: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynBridge_nativeAttach(
    mut env: JNIEnv,
    class: JClass,
    context: JObject,
) {
    let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(&class)) else {
        return;
    };
    unsafe {
        rune_notify::android::init(vm.get_java_vm_pointer().cast(), context.as_raw().cast());
    }
    let _ = &mut env;
    let _ = HOST.set((vm, class));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynReplyService_nativeStop(
    _env: JNIEnv,
    _class: JClass,
) {
    crate::background::stop_all();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynReplyService_nativeAnswer(
    mut env: JNIEnv,
    _class: JClass,
    token: JString,
    yes: jni::sys::jboolean,
) {
    if let Ok(token) = env.get_string(&token).map(String::from) {
        crate::background::answer(&token, yes != 0);
    }
}

pub fn call(method: &str, args: &str) -> Result<String, String> {
    let (vm, class) = HOST.get().ok_or("the Android bridge is not attached yet")?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let result = env.with_local_frame(8, |env| -> jni::errors::Result<String> {
        let method = env.new_string(method)?;
        let args = env.new_string(args)?;
        let class: &JClass = class.as_obj().into();
        let reply = env
            .call_static_method(
                class,
                "call",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&method), JValue::Object(&args)],
            )?
            .l()?;
        let reply = JString::from(reply);
        Ok(env.get_string(&reply)?.into())
    });
    result.map_err(|e| {
        let _ = env.exception_clear();
        e.to_string()
    })
}
