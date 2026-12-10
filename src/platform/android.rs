use std::sync::OnceLock;

use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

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
