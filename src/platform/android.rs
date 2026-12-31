use std::sync::OnceLock;

use jni::objects::{GlobalRef, JClass, JFloatArray, JObject, JString, JValue};
use jni::sys::{jfloat, jfloatArray, jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use parking_lot::Mutex;

use crate::screen::pointer::{Area, Spot};
use crate::screen::show;
use crate::screen::spot::{self, Share};

const TOP: Share = [0.5, 0.0];
const NEAR: f32 = 28.0;

struct Listener {
    key: String,
    wake: crate::agent::Wake,
    heard: Vec<(String, String)>,
}

static PAGE: Mutex<Option<Listener>> = Mutex::new(None);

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

type Seen = (String, Vec<u8>);

static PREVIEW: Mutex<Option<crate::agent::Wake>> = Mutex::new(None);
static SAID: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static ANSWERED: Mutex<Vec<(u64, u8)>> = Mutex::new(Vec::new());
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

pub fn watch(wake: crate::agent::Wake) {
    *PREVIEW.lock() = Some(wake);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynBridge_nativePageAnswer(
    _env: JNIEnv,
    _class: JClass,
    number: jlong,
    reply: jint,
) {
    ANSWERED.lock().push((number as u64, reply as u8));
    let wake = PAGE.lock().as_ref().map(|page| page.wake.clone());
    if let Some(wake) = wake {
        wake();
    }
}

pub fn answered() -> Vec<(u64, u8)> {
    std::mem::take(&mut *ANSWERED.lock())
}

pub fn said() -> Vec<(String, String)> {
    std::mem::take(&mut *SAID.lock())
}

pub fn seen() -> Vec<Seen> {
    std::mem::take(&mut *SEEN.lock())
}

fn previewed() {
    let wake = PREVIEW.lock().clone();
    if let Some(wake) = wake {
        wake();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynBridge_nativePreviewSaid(
    mut env: JNIEnv,
    _class: JClass,
    key: JString,
    message: JString,
) {
    let key = env.get_string(&key).map(String::from);
    let message = env.get_string(&message).map(String::from);
    if let (Ok(key), Ok(message)) = (key, message) {
        if message.contains("\"t\":\"tool\"") {
            return;
        }
        SAID.lock().push((key, message));
        previewed();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynBridge_nativePreviewDone(
    mut env: JNIEnv,
    _class: JClass,
    key: JString,
    picture: jni::objects::JByteArray,
) {
    let Ok(key) = env.get_string(&key).map(String::from) else {
        return;
    };
    let picture = env.convert_byte_array(&picture).unwrap_or_default();
    SEEN.lock().push((key, picture));
    previewed();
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
    show::painted_by(|| {
        let _ = call("screenShow", "{}");
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativeShown(env: JNIEnv, _class: JClass) -> jstring {
    let (shown, wake) = show::view();
    let now = serde_json::json!({ "shown": shown, "wake": wake.map(|wake| wake.as_millis() as u64 + 1) });
    env.new_string(now.to_string()).map_or(std::ptr::null_mut(), JString::into_raw)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativePicture(
    env: JNIEnv,
    _class: JClass,
    home_x: jfloat,
    home_y: jfloat,
) -> jfloatArray {
    show::home_at(0, [home_x, home_y]);
    let flat = show::picture().flat();
    env.new_float_array(flat.len() as i32)
        .and_then(|made| env.set_float_array_region(&made, 0, &flat).map(|()| made.into_raw()))
        .unwrap_or(std::ptr::null_mut())
}

static STANDS: Mutex<Option<Spot>> = Mutex::new(None);

fn free(env: &JNIEnv, room: &JFloatArray) -> Area {
    let mut free = [0.0; 4];
    let _ = env.get_float_array_region(room, 0, &mut free);
    free
}

fn stands(free: Area, size: Spot) -> Spot {
    spot::placed(free, size, show::place().unwrap_or(TOP))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativePlace(
    env: JNIEnv,
    _class: JClass,
    room: JFloatArray,
    wide: jfloat,
    high: jfloat,
) -> jfloatArray {
    let (free, size) = (free(&env, &room), [wide, high]);
    let [x, y] = stands(free, size);
    let mut aside = STANDS.lock();
    *aside = spot::clear(free, size, [x, y, wide, high], *aside, &show::avoid());
    let at = aside.unwrap_or([x, y]);
    env.new_float_array(2)
        .and_then(|made| env.set_float_array_region(&made, 0, &at).map(|()| made.into_raw()))
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativeMoved(
    env: JNIEnv,
    _class: JClass,
    room: JFloatArray,
    wide: jfloat,
    high: jfloat,
    x: jfloat,
    y: jfloat,
) {
    let (free, size) = (free(&env, &room), [wide, high]);
    let home = spot::placed(free, size, TOP);
    let near = (x - home[0]).abs() < NEAR && (y - home[1]).abs() < NEAR;
    *STANDS.lock() = None;
    show::keep_place((!near).then(|| spot::share(free, size, [x, y])));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativeAsked(
    _env: JNIEnv,
    _class: JClass,
    x: jfloat,
    y: jfloat,
    wide: jfloat,
    high: jfloat,
) {
    show::asks_at([x, y, wide, high]);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativeDo(mut env: JNIEnv, _class: JClass, what: JString) {
    match env.get_string(&what).map(String::from).as_deref() {
        Ok("stop") => {
            crate::background::stop_all();
            show::stop();
        }
        Ok("on") => show::go_on(),
        Ok("close") => show::close(),
        Ok("undo") => show::undo(),
        Ok("talk") => {
            show::talk(true);
            crate::helper::interject(true);
        }
        Ok("listen") => crate::helper::interject(true),
        Ok("hush") => {
            show::waits();
            crate::helper::interject(false);
        }
        Ok("waits") => show::waits(),
        Ok("quiet") => {
            show::talk(false);
            crate::helper::interject(false);
        }
        _ => {}
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativeTell(mut env: JNIEnv, _class: JClass, words: JString) {
    show::talk(false);
    if let Ok(words) = env.get_string(&words) {
        crate::helper::tell(words.into());
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynOverlay_nativeAnswer(
    _env: JNIEnv,
    _class: JClass,
    id: jlong,
    code: jlong,
) {
    show::answer(id as u64, code);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynReplyService_nativeStop(
    _env: JNIEnv,
    _class: JClass,
) {
    crate::background::stop_all();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynReplyService_nativePause(_env: JNIEnv, _class: JClass) {
    crate::link::standby::pause();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynReplyService_nativeMoved(_env: JNIEnv, _class: JClass) {
    crate::link::standby::hurry(true);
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynNotesService_nativeStop(_env: JNIEnv, _class: JClass) {
    crate::notes::stop();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynUpdates_nativeWanted(
    _env: JNIEnv,
    _class: JClass,
) {
    crate::update::want();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynUpdateCheck_nativeLook(
    _env: JNIEnv,
    _class: JClass,
    alone: jni::sys::jboolean,
) {
    let _ = std::panic::catch_unwind(|| crate::update::look(alone != 0));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynDocumentCheck_nativeDates(_env: JNIEnv, _class: JClass) {
    let _ = std::panic::catch_unwind(|| {
        let now = chrono::Local::now();
        if crate::personal::expiry::awake(now) {
            crate::personal::expiry::tend(&crate::state::shared_state(), now);
        }
    });
}

static CLOSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynRoutines_nativeRun(_env: JNIEnv, _class: JClass) {
    let _ = std::panic::catch_unwind(|| {
        CLOSED.store(false, std::sync::atomic::Ordering::Release);
        crate::routines::keep::while_closed(&crate::state::shared_state(), &CLOSED);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynRoutines_nativePlan(_env: JNIEnv, _class: JClass) {
    let _ = std::panic::catch_unwind(|| crate::routines::wake::plan_again(&crate::state::shared_state()));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_mfhapps_orryn_OrrynRoutines_nativeStop(_env: JNIEnv, _class: JClass) {
    CLOSED.store(true, std::sync::atomic::Ordering::Release);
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
