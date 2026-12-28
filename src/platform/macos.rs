use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, class, define_class, msg_send, sel,
};
use objc2_app_kit::{NSPasteboard, NSPasteboardTypePNG, NSRunningApplication, NSScreen};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_contacts::{
    CNAuthorizationStatus, CNContact, CNContactEmailAddressesKey, CNContactFamilyNameKey,
    CNContactFetchRequest, CNContactGivenNameKey, CNContactOrganizationNameKey,
    CNContactPhoneNumbersKey, CNContactStore, CNEntityType, CNKeyDescriptor,
};
use objc2_core_location::{
    CLAuthorizationStatus, CLLocation, CLLocationManager, CLLocationManagerDelegate,
};
use objc2_event_kit::{EKAuthorizationStatus, EKEntityType, EKEvent, EKEventStore, EKSpan};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSOperationQueue,
    NSProcessInfo, NSProcessInfoThermalState, NSSortDescriptor, NSString, NSURL, ns_string,
};
use objc2_photos::{
    PHAccessLevel, PHAsset, PHAssetMediaType, PHAssetResource, PHAuthorizationStatus,
    PHFetchOptions, PHPhotoLibrary,
};
use serde_json::{Value, json};

use super::desktop::Status;
use crate::notify::Design;

const ANSWER: Duration = Duration::from_secs(120);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: *const std::ffi::c_void) -> u8;
}

fn status_of(raw: isize, allowed: &[isize]) -> Status {
    match raw {
        0 => Status::Unasked,
        raw if allowed.contains(&raw) => Status::Allowed,
        _ => Status::Refused,
    }
}

pub fn controls(ask: bool) -> bool {
    let options = NSDictionary::from_slices(
        &[ns_string!("AXTrustedCheckOptionPrompt")],
        &[&*NSNumber::new_bool(ask)],
    );
    unsafe { AXIsProcessTrustedWithOptions(Retained::as_ptr(&options).cast()) != 0 }
}

fn forget_older_build() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let installed = std::env::current_exe()
        .is_ok_and(|exe| exe.to_string_lossy().contains(".app/Contents/MacOS/"));
    if installed && !controls(false) {
        ONCE.call_once(|| {
            let _ = std::process::Command::new("/usr/bin/tccutil")
                .args(["reset", "Accessibility", "com.mfhapps.orryn"])
                .output();
        });
    }
}

pub fn status(key: &str) -> Status {
    unsafe {
        match key {
            "contacts" => status_of(
                CNContactStore::authorizationStatusForEntityType(CNEntityType::Contacts).0,
                &[
                    CNAuthorizationStatus::Authorized.0,
                    CNAuthorizationStatus::Limited.0,
                ],
            ),
            "calendar" => status_of(
                EKEventStore::authorizationStatusForEntityType(EKEntityType::Event).0,
                &[EKAuthorizationStatus::FullAccess.0],
            ),
            "photos" => status_of(
                PHPhotoLibrary::authorizationStatusForAccessLevel(PHAccessLevel::ReadWrite).0,
                &[
                    PHAuthorizationStatus::Authorized.0,
                    PHAuthorizationStatus::Limited.0,
                ],
            ),
            "location" => {
                #[allow(deprecated)]
                let now = CLLocationManager::authorizationStatus_class();
                status_of(
                    now.0 as isize,
                    &[
                        CLAuthorizationStatus::AuthorizedAlways.0 as isize,
                        CLAuthorizationStatus::AuthorizedWhenInUse.0 as isize,
                    ],
                )
            }
            "microphone" => {
                let kind = AVMediaTypeAudio.map(|kind| AVCaptureDevice::authorizationStatusForMediaType(kind));
                status_of(
                    kind.map_or(0, |now| now.0),
                    &[AVAuthorizationStatus::Authorized.0],
                )
            }
            "control" => {
                if controls(false) {
                    Status::Allowed
                } else {
                    Status::Unasked
                }
            }
            _ => Status::Unasked,
        }
    }
}

fn answered(answers: &Receiver<bool>) -> bool {
    answers.recv_timeout(ANSWER).unwrap_or(false)
}

pub fn ask(key: &str) -> bool {
    let (tell, answers) = channel();
    match key {
        "contacts" => {
            let store = unsafe { CNContactStore::new() };
            let done = RcBlock::new(move |granted: Bool, _: *mut NSError| {
                let _ = tell.send(granted.as_bool());
            });
            unsafe {
                store.requestAccessForEntityType_completionHandler(CNEntityType::Contacts, &done)
            };
            answered(&answers)
        }
        "calendar" => {
            let store = unsafe { EKEventStore::new() };
            let done = RcBlock::new(move |granted: Bool, _: *mut NSError| {
                let _ = tell.send(granted.as_bool());
            });
            let modern: bool = unsafe {
                msg_send![&*store, respondsToSelector: sel!(requestFullAccessToEventsWithCompletion:)]
            };
            #[allow(deprecated)]
            unsafe {
                if modern {
                    store.requestFullAccessToEventsWithCompletion(RcBlock::as_ptr(&done));
                } else {
                    store.requestAccessToEntityType_completion(
                        EKEntityType::Event,
                        RcBlock::as_ptr(&done),
                    );
                }
            }
            answered(&answers)
        }
        "photos" => {
            let done = RcBlock::new(move |now: PHAuthorizationStatus| {
                let _ = tell.send(
                    now == PHAuthorizationStatus::Authorized
                        || now == PHAuthorizationStatus::Limited,
                );
            });
            unsafe {
                PHPhotoLibrary::requestAuthorizationForAccessLevel_handler(
                    PHAccessLevel::ReadWrite,
                    &done,
                )
            };
            answered(&answers)
        }
        "location" => {
            on_main(|_| with_manager(|manager| unsafe { manager.requestWhenInUseAuthorization() }));
            let asked = Instant::now();
            while status("location") == Status::Unasked && asked.elapsed() < ANSWER {
                std::thread::sleep(Duration::from_millis(300));
            }
            status("location") == Status::Allowed
        }
        "microphone" => {
            let done = RcBlock::new(move |granted: Bool| {
                let _ = tell.send(granted.as_bool());
            });
            let Some(kind) = (unsafe { AVMediaTypeAudio }) else {
                return false;
            };
            unsafe {
                AVCaptureDevice::requestAccessForMediaType_completionHandler(kind, &done);
            }
            answered(&answers)
        }
        "control" => {
            forget_older_build();
            controls(true)
        }
        _ => false,
    }
}

pub fn on_main<T: Send + 'static>(
    work: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
) -> Option<T> {
    if let Some(mtm) = MainThreadMarker::new() {
        return Some(work(mtm));
    }
    let (tell, answer) = channel();
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        if let (Some(work), Some(mtm)) = (work.take(), MainThreadMarker::new()) {
            let _ = tell.send(work(mtm));
        }
    });
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
    answer.recv_timeout(Duration::from_secs(10)).ok()
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrrynLocationDelegate"]
    #[ivars = RefCell<Option<String>>]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl CLLocationManagerDelegate for Delegate {
        #[unsafe(method(locationManager:didUpdateLocations:))]
        fn updated(&self, _: &CLLocationManager, _: &NSArray<CLLocation>) {
            self.ivars().replace(None);
        }

        #[unsafe(method(locationManager:didFailWithError:))]
        fn failed(&self, _: &CLLocationManager, error: &NSError) {
            self.ivars()
                .replace(Some(error.localizedDescription().to_string()));
        }
    }
);

thread_local! {
    static MANAGER: RefCell<Option<(Retained<CLLocationManager>, Retained<Delegate>)>> =
        const { RefCell::new(None) };
}

fn with_manager<T>(work: impl FnOnce(&CLLocationManager) -> T) -> Option<T> {
    let mtm = MainThreadMarker::new()?;
    MANAGER.with_borrow_mut(|slot| {
        let (manager, _) = slot.get_or_insert_with(|| {
            let delegate = Delegate::alloc(mtm).set_ivars(RefCell::new(None));
            let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
            let manager = unsafe { CLLocationManager::new() };
            unsafe { manager.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
            (manager, delegate)
        });
        Some(work(manager))
    })
}

fn last_failure() -> Option<String> {
    MANAGER.with_borrow(|slot| {
        slot.as_ref()
            .and_then(|(_, delegate)| delegate.ivars().borrow().clone())
    })
}

pub fn location() -> Result<Value, String> {
    let started = Instant::now();
    on_main(|_| with_manager(|manager| unsafe { manager.startUpdatingLocation() }));
    let mut found = None;
    let mut failure = None;
    while found.is_none() && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(400));
        let seen = on_main(|_| {
            let place = with_manager(|manager| unsafe { manager.location() })
                .flatten()
                .map(|place| unsafe {
                    let at = place.coordinate();
                    [
                        at.latitude,
                        at.longitude,
                        place.altitude(),
                        place.horizontalAccuracy(),
                    ]
                })
                .filter(|place| place[3] >= 0.0);
            (place, last_failure())
        });
        if let Some((place, error)) = seen {
            found = place;
            failure = error;
        }
    }
    on_main(|_| with_manager(|manager| unsafe { manager.stopUpdatingLocation() }));
    let [latitude, longitude, altitude, accuracy] =
        found.ok_or_else(|| failure.unwrap_or_else(|| "this Mac did not report a place".into()))?;
    Ok(json!({
        "latitude": latitude,
        "longitude": longitude,
        "altitude": altitude,
        "accuracy": accuracy,
    }))
}

pub fn location_enabled() -> bool {
    unsafe { CLLocationManager::locationServicesEnabled_class() }
}

fn person(contact: &CNContact) -> Value {
    unsafe {
        let name = format!("{} {}", contact.givenName(), contact.familyName());
        let name = match name.trim() {
            "" => contact.organizationName().to_string(),
            name => name.to_string(),
        };
        let phones: Vec<Value> = contact
            .phoneNumbers()
            .iter()
            .map(|entry| {
                let label = entry.label().map(|l| l.to_string()).unwrap_or_default();
                json!({
                    "number": entry.value().stringValue().to_string(),
                    "label": label.trim_start_matches("_$!<").trim_end_matches(">!$_"),
                })
            })
            .collect();
        let emails: Vec<String> = contact
            .emailAddresses()
            .iter()
            .map(|entry| entry.value().to_string())
            .collect();
        json!({"display_name": name, "phones": phones, "emails": emails})
    }
}

pub fn contacts(query: &str) -> Result<Value, String> {
    let store = unsafe { CNContactStore::new() };
    let keys: [&ProtocolObject<dyn CNKeyDescriptor>; 5] = unsafe {
        [
            ProtocolObject::from_ref(CNContactGivenNameKey),
            ProtocolObject::from_ref(CNContactFamilyNameKey),
            ProtocolObject::from_ref(CNContactOrganizationNameKey),
            ProtocolObject::from_ref(CNContactPhoneNumbersKey),
            ProtocolObject::from_ref(CNContactEmailAddressesKey),
        ]
    };
    let keys = NSArray::from_slice(&keys);
    if !query.is_empty() {
        let found = unsafe {
            let wanted = CNContact::predicateForContactsMatchingName(&NSString::from_str(query));
            store.unifiedContactsMatchingPredicate_keysToFetch_error(&wanted, &keys)
        }
        .map_err(|e| e.localizedDescription().to_string())?;
        return Ok(found.iter().take(50).map(|c| person(&c)).collect());
    }
    let people = RefCell::new(Vec::new());
    let request = unsafe {
        CNContactFetchRequest::initWithKeysToFetch(CNContactFetchRequest::alloc(), &keys)
    };
    let each = RcBlock::new(|contact: NonNull<CNContact>, stop: NonNull<Bool>| {
        let mut people = people.borrow_mut();
        people.push(person(unsafe { contact.as_ref() }));
        if people.len() >= 50 {
            unsafe { *stop.as_ptr() = Bool::YES };
        }
    });
    let mut error = None;
    let done = unsafe {
        store.enumerateContactsWithFetchRequest_error_usingBlock(&request, Some(&mut error), &each)
    };
    drop(each);
    if !done && let Some(error) = error {
        return Err(error.localizedDescription().to_string());
    }
    Ok(Value::Array(people.into_inner()))
}

fn date(ms: i64) -> Retained<NSDate> {
    NSDate::dateWithTimeIntervalSince1970(ms as f64 / 1000.0)
}

fn millis(date: &NSDate) -> i64 {
    (date.timeIntervalSince1970() * 1000.0) as i64
}

pub fn calendars() -> Value {
    let store = unsafe { EKEventStore::new() };
    let entry = |id: String, name: String, writable: bool| json!({"id": id, "name": name, "is_read_only": !writable});
    unsafe {
        let preferred = store.defaultCalendarForNewEvents();
        let all = store.calendarsForEntityType(EKEntityType::Event);
        preferred
            .into_iter()
            .chain(all.iter())
            .map(|calendar| {
                entry(
                    calendar.calendarIdentifier().to_string(),
                    calendar.title().to_string(),
                    calendar.allowsContentModifications(),
                )
            })
            .collect()
    }
}

pub fn events(start_ms: i64, end_ms: i64) -> Value {
    let store = unsafe { EKEventStore::new() };
    unsafe {
        let range = store.predicateForEventsWithStartDate_endDate_calendars(
            &date(start_ms),
            &date(end_ms),
            None,
        );
        store
            .eventsMatchingPredicate(&range)
            .iter()
            .take(100)
            .map(|event| {
                let text = |value: Option<Retained<NSString>>| {
                    value.map(|v| v.to_string()).unwrap_or_default()
                };
                json!({
                    "title": event.title().to_string(),
                    "description": text(event.notes()),
                    "location": text(event.location()),
                    "start_ms": millis(&event.startDate()),
                    "end_ms": millis(&event.endDate()),
                    "all_day": event.isAllDay(),
                })
            })
            .collect()
    }
}

pub fn create_event(args: &Value) -> Result<(), String> {
    let text = |key: &str| NSString::from_str(args[key].as_str().unwrap_or_default());
    let at = |key: &str| args[key].as_i64().ok_or("the event has no time");
    let (start, end) = (at("start_ms")?, at("end_ms")?);
    unsafe {
        let store = EKEventStore::new();
        let calendar = store
            .calendarWithIdentifier(&text("calendar_id"))
            .ok_or("that calendar was not found")?;
        let event = EKEvent::eventWithEventStore(&store);
        event.setTitle(Some(&text("title")));
        event.setNotes(Some(&text("description")));
        event.setLocation(Some(&text("location")));
        event.setStartDate(Some(&date(start)));
        event.setEndDate(Some(&date(end)));
        event.setCalendar(Some(&calendar));
        store
            .saveEvent_span_error(&event, EKSpan::ThisEvent)
            .map_err(|e| e.localizedDescription().to_string())
    }
}

pub fn photos(limit: usize) -> String {
    unsafe {
        let options = PHFetchOptions::new();
        let newest = NSSortDescriptor::sortDescriptorWithKey_ascending(
            Some(ns_string!("creationDate")),
            false,
        );
        options.setSortDescriptors(Some(&NSArray::from_slice(&[&*newest])));
        let found =
            PHAsset::fetchAssetsWithMediaType_options(PHAssetMediaType::Image, Some(&options));
        let total = found.count();
        let mut out = format!("TOTAL|{total}");
        for at in 0..total.min(limit) {
            let photo = found.objectAtIndex(at);
            let name = PHAssetResource::assetResourcesForAsset(&photo)
                .firstObject()
                .map(|file| file.originalFilename().to_string())
                .unwrap_or_else(|| "Photo".into());
            let taken = photo
                .creationDate()
                .map_or(0, |date| date.timeIntervalSince1970() as i64);
            out.push_str(&format!(
                "\n{}|0|{taken}|{}x{}",
                name.replace(['|', '\n'], " "),
                photo.pixelWidth(),
                photo.pixelHeight()
            ));
        }
        out
    }
}

pub fn bluetooth() -> Result<String, String> {
    let raw = super::desktop::capture(
        "/usr/sbin/system_profiler",
        &["SPBluetoothDataType", "-json"],
    )?;
    let report: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let info = &report["SPBluetoothDataType"][0];
    let on = info["controller_properties"]["controller_state"]
        .as_str()
        .is_some_and(|state| state.ends_with("on"));
    let mut out = format!("STATE|{}", if on { "On" } else { "Off" });
    for (group, state) in [
        ("device_connected", "Connected"),
        ("device_not_connected", "Not connected"),
    ] {
        for device in info[group].as_array().into_iter().flatten() {
            for name in device.as_object().into_iter().flat_map(|d| d.keys()) {
                out.push_str(&format!("\nDEVICE|{}|{state}", name.replace('|', " ")));
            }
        }
    }
    Ok(out)
}

pub fn photo_to_jpeg(from: &str, to: &str) -> Result<(), String> {
    let done = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg", "-Z", "2560", from, "--out", to])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if done.success() { Ok(()) } else { Err("The picture could not be converted".into()) }
}

pub fn heat() -> u8 {
    match NSProcessInfo::processInfo().thermalState() {
        NSProcessInfoThermalState::Critical => 2,
        NSProcessInfoThermalState::Serious => 1,
        _ => 0,
    }
}

pub fn battery() -> Option<Value> {
    let raw = super::desktop::capture("/usr/bin/pmset", &["-g", "batt"]).ok()?;
    let line = raw.lines().find(|line| line.contains('%'))?;
    let digits = line.split('%').next()?;
    let level: i32 = digits
        .rsplit(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    let state = if line.contains("discharging") {
        "On battery"
    } else if line.contains("charging") {
        "Charging"
    } else {
        "Plugged in"
    };
    Some(json!({"level": level, "state": state, "saver": saving_power()}))
}

pub fn saving_power() -> bool {
    NSProcessInfo::processInfo().isLowPowerModeEnabled()
}

pub fn clipboard() -> Result<String, String> {
    super::desktop::capture("/usr/bin/pbpaste", &["-Prefer", "txt"])
}

fn put_picture(board: &NSPasteboard, path: &str) -> Result<(), String> {
    let data = NSData::dataWithContentsOfFile(&NSString::from_str(path)).ok_or("The picture could not be read")?;
    board.clearContents();
    if board.setData_forType(Some(&data), unsafe { NSPasteboardTypePNG }) {
        Ok(())
    } else {
        Err("The picture could not be copied".into())
    }
}

pub fn copy_picture(path: &str) -> Result<(), String> {
    put_picture(&NSPasteboard::generalPasteboard(), path)
}

fn script(line: &str) -> bool {
    std::process::Command::new("/usr/bin/osascript")
        .args(["-e", line])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn volume(action: &str, level: usize) -> bool {
    let now = "(output volume of (get volume settings))";
    script(&match action {
        "up" => format!("set volume output volume ({now} + 12) without output muted"),
        "down" => format!("set volume output volume ({now} - 12)"),
        "mute" => "set volume with output muted".into(),
        "unmute" => "set volume without output muted".into(),
        "to" => format!("set volume output volume {}", level.min(100)),
        _ => return false,
    })
}

pub fn media(action: &str) -> bool {
    let word = match action {
        "play" => "play",
        "pause" => "pause",
        "next" => "next track",
        "previous" => "previous track",
        _ => return false,
    };
    let players = [("com.spotify.client", "Spotify"), ("com.apple.Music", "Music")];
    let open = players.iter().find(|(id, _)| {
        !NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id)).is_empty()
    });
    if let Some((_, name)) = open
        && script(&format!("tell application \"{name}\" to {word}"))
    {
        return true;
    }
    super::macos_screen::media_key(action)
}

pub fn open_app(name: &str) -> bool {
    std::process::Command::new("/usr/bin/open")
        .args(["-a", name])
        .status()
        .is_ok_and(|status| status.success())
}

fn attached(path: &str) -> Option<Retained<AnyObject>> {
    if path.is_empty() {
        return None;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    unsafe {
        msg_send![
            class!(UNNotificationAttachment),
            attachmentWithIdentifier: ns_string!("picture"),
            URL: &*url,
            options: std::ptr::null::<AnyObject>(),
            error: std::ptr::null_mut::<*mut NSError>()
        ]
    }
}

fn category(id: &str, design: &Design) -> Retained<AnyObject> {
    let actions: Vec<Retained<AnyObject>> = design
        .buttons
        .iter()
        .enumerate()
        .map(|(at, button)| unsafe {
            msg_send![
                class!(UNNotificationAction),
                actionWithIdentifier: &*NSString::from_str(&format!("link{at}")),
                title: &*NSString::from_str(&button.label),
                options: 0usize
            ]
        })
        .collect();
    unsafe {
        msg_send![
            class!(UNNotificationCategory),
            categoryWithIdentifier: &*NSString::from_str(id),
            actions: &*NSArray::from_retained_slice(&actions),
            intentIdentifiers: &*NSArray::<NSString>::new(),
            options: 0usize
        ]
    }
}

pub fn notify(id: &str, design: &Design) -> bool {
    let (tell, answer) = channel();
    let done = RcBlock::new(move |error: *mut NSError| {
        let _ = tell.send(error.is_null());
    });
    objc2::rc::autoreleasepool(|_| unsafe {
        let content: Retained<AnyObject> = msg_send![class!(UNMutableNotificationContent), new];
        let text = NSString::from_str;
        let _: () = msg_send![&*content, setTitle: &*text(&design.title)];
        let _: () = msg_send![&*content, setSubtitle: &*text(&design.subtitle)];
        let _: () = msg_send![&*content, setBody: &*text(&design.whole_body())];
        if design.quiet {
            const PASSIVE: usize = 0;
            let _: () = msg_send![&*content, setInterruptionLevel: PASSIVE];
        }
        if !design.silent {
            let sound: Option<Retained<AnyObject>> =
                msg_send![class!(UNNotificationSound), defaultSound];
            let _: () = msg_send![&*content, setSound: sound.as_deref()];
        }
        if let Some(picture) = attached(&design.image).or_else(|| attached(&design.icon)) {
            let _: () =
                msg_send![&*content, setAttachments: &*NSArray::from_retained_slice(&[picture])];
        }
        let center: Retained<AnyObject> =
            msg_send![class!(UNUserNotificationCenter), currentNotificationCenter];
        if !design.buttons.is_empty() {
            let names: Vec<_> = (0..design.buttons.len())
                .map(|at| text(&format!("link{at}")))
                .collect();
            let links: Vec<_> = design.buttons.iter().map(|b| text(&b.link)).collect();
            let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
            let info = NSDictionary::from_retained_objects(&names, &links);
            let _: () = msg_send![&*content, setUserInfo: &*info];
            let _: () = msg_send![&*content, setCategoryIdentifier: &*text(id)];
        }
        let request: Retained<AnyObject> = msg_send![
            class!(UNNotificationRequest),
            requestWithIdentifier: &*text(id),
            content: &*content,
            trigger: std::ptr::null::<AnyObject>()
        ];
        if design.buttons.is_empty() {
            let _: () = msg_send![
                &*center,
                addNotificationRequest: &*request,
                withCompletionHandler: &*done
            ];
        } else {
            let mine = category(id, design);
            let held = center.clone();
            let add = RcBlock::new(move |known: *mut AnyObject| {
                let all: Retained<AnyObject> = msg_send![known, setByAddingObject: &*mine];
                let _: () = msg_send![&*held, setNotificationCategories: &*all];
                let _: () = msg_send![
                    &*held,
                    addNotificationRequest: &*request,
                    withCompletionHandler: &*done
                ];
            });
            let _: () = msg_send![&*center, getNotificationCategoriesWithCompletionHandler: &*add];
        }
    });
    answer
        .recv_timeout(Duration::from_secs(10))
        .unwrap_or(false)
}

pub fn to_front() {
    on_main(|_| rune_notify::bring_to_front());
}

pub fn notch(wide: f32, high: f32) -> f32 {
    let Some(main) = objc2::MainThreadMarker::new() else {
        return 0.0;
    };
    let same = |screen: &NSScreen| {
        let size = screen.frame().size;
        (size.width as f32 - wide).abs() < 1.0 && (size.height as f32 - high).abs() < 1.0
    };
    NSScreen::screens(main).iter().filter(|screen| same(screen)).map(|screen| screen.safeAreaInsets().top as f32).fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_put_on_the_clipboard_as_a_picture() {
        let path = std::env::temp_dir().join(format!("orryn-{}.png", uuid::Uuid::new_v4().simple()));
        image::DynamicImage::new_rgb8(8, 8).save(&path).unwrap();
        let board = NSPasteboard::pasteboardWithUniqueName();
        put_picture(&board, &path.to_string_lossy()).unwrap();
        let there = board.dataForType(unsafe { NSPasteboardTypePNG }).map(|data| data.to_vec());
        assert_eq!(there, std::fs::read(&path).ok());
        assert!(put_picture(&board, "/nowhere.png").is_err());
        std::fs::remove_file(path).unwrap();
        unsafe { objc2::msg_send![&board, releaseGlobally] }
    }
}
