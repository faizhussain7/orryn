use std::sync::Once;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{Value, json};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationScrollPattern, IUIAutomationSelectionItemPattern,
    IUIAutomationTogglePattern, IUIAutomationValuePattern, ScrollAmount_LargeDecrement,
    ScrollAmount_LargeIncrement, ScrollAmount_NoAmount, ToggleState_On, TreeScope_Descendants,
    UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId,
    UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_DataItemControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_ExpandCollapsePatternId, UIA_HyperlinkControlTypeId, UIA_InvokePatternId,
    UIA_IsEnabledPropertyId, UIA_IsOffscreenPropertyId, UIA_IsPasswordPropertyId,
    UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_NamePropertyId,
    UIA_RadioButtonControlTypeId, UIA_ScrollPatternId, UIA_SelectionItemPatternId,
    UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId, UIA_TextControlTypeId,
    UIA_TogglePatternId, UIA_TreeItemControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, LASTINPUTINFO, MOUSE_EVENT_FLAGS, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VkKeyScanW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SPI_GETWORKAREA, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursorPos, SetForegroundWindow, SetWindowPos, ShowWindow,
    SystemParametersInfoW, WindowFromPoint,
};
use windows::core::{BOOL, BSTR, PWSTR, w};

use super::desktop::{arrived, marked, moved, settled, until};
use super::windows::powershell;

const OPENING: Duration = Duration::from_secs(12);
const READING: Duration = Duration::from_secs(4);
const MOST: usize = 90;
const LABEL: usize = 140;
const NOTCH: i32 = 120;
const HOLD: Duration = Duration::from_millis(250);
const ARRIVING: Duration = Duration::from_millis(600);
const LIFT: i32 = 14;

struct Seen {
    element: IUIAutomationElement,
    label: String,
    edit: bool,
    secret: bool,
}

struct Shared<T>(T);

unsafe impl<T> Send for Shared<T> {}

static SEEN: Mutex<Shared<Vec<Seen>>> = Mutex::new(Shared(Vec::new()));
static USED: Mutex<Option<(String, isize, u32)>> = Mutex::new(None);

fn said(error: windows::core::Error) -> String {
    let message = error.message().to_string();
    if message.trim().is_empty() {
        "Windows could not do that".into()
    } else {
        message
    }
}

fn automation() -> Result<IUIAutomation, String> {
    static READY: Once = Once::new();
    READY.call_once(|| {
        let _ = unsafe { CoIncrementMTAUsage() };
    });
    unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.map_err(said)
}

fn clean(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(LABEL)
        .collect()
}

fn title(window: HWND) -> String {
    let mut text = [0u16; 512];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

fn owner(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

fn program(pid: u32) -> String {
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return String::new();
    };
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    let read = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    };
    let _ = unsafe { CloseHandle(process) };
    if read.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&path[..length as usize])
        .rsplit('\\')
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

fn identity(window: HWND) -> (String, String) {
    let exe = program(owner(window));
    let title = title(window);
    let name = if title.trim().is_empty() {
        exe.trim_end_matches(".exe").to_string()
    } else {
        clean(&title)
    };
    let id = if exe == "applicationframehost.exe" {
        format!("{exe}|{name}")
    } else {
        exe
    };
    (id, name)
}

fn matches(window: HWND, name: &str) -> bool {
    let whole = format!("{} {}", title(window), program(owner(window))).to_lowercase();
    name.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| word.chars().count() >= 3 && whole.contains(word))
}

unsafe extern "system" fn gather(window: HWND, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    if unsafe { IsWindowVisible(window) }.as_bool() && !title(window).is_empty() {
        list.push(window);
    }
    BOOL(1)
}

fn windows_open() -> Vec<HWND> {
    let mut list: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(gather), LPARAM(&raw mut list as isize)) };
    list.retain(|window| owner(*window) != std::process::id());
    list
}

pub fn find(wanted: &str) -> Result<Value, String> {
    const FIND: &str = r#"$n=[WildcardPattern]::Escape($env:ORRYN_APP)
$a=Get-StartApps | Where-Object { $_.Name -like "*$n*" -and $_.Name -notlike "*uninstall*" } | Sort-Object { $_.Name.Length } | Select-Object -First 1
if (-not $a) { exit 1 }
$a.Name; $a.AppID"#;
    let missing = || format!("No installed app is called {wanted}");
    let out = powershell(FIND)
        .env("ORRYN_APP", wanted)
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    match (lines.next(), lines.next()) {
        (Some(name), Some(id)) => Ok(json!({ "id": id, "name": name })),
        _ => Err(missing()),
    }
}

fn raise(window: HWND) -> bool {
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
    until(ARRIVING, || unsafe { GetForegroundWindow() == window })
}

fn window_of(name: &str, except: HWND) -> Option<HWND> {
    windows_open().into_iter().find(|window| *window != except && matches(*window, name))
}

pub fn peek(id: &str, name: &str, _back: &str) -> Result<Value, String> {
    let here = unsafe { GetForegroundWindow() };
    let there = match window_of(name, here) {
        Some(there) => there,
        None => {
            open(id, name, "")?;
            let there = unsafe { GetForegroundWindow() };
            if !raise(here) {
                return Err("The first app did not come back to the front".into());
            }
            there
        }
    };
    let whole = frame(there)?;
    let items: Vec<Value> = gathered(there)?.iter().map(|item| told(item, Some(whole))).collect();
    let (id, name) = identity(there);
    Ok(json!({ "id": id, "name": name, "items": items }))
}

fn told(item: &Found, whole: Option<RECT>) -> Value {
    json!({
        "kind": item.kind,
        "label": item.label,
        "value": item.value,
        "tap": item.kind != "text",
        "edit": item.kind == "field",
        "tag": item.tag,
        "place": whole.map(|whole| share(&whole, &item.place)),
    })
}

pub fn open(id: &str, name: &str, link: &str) -> Result<Value, String> {
    let ready = windows_open()
        .into_iter()
        .find(|window| matches(*window, name))
        .is_some_and(raise);
    if !ready {
        let started = powershell("Start-Process (\"shell:AppsFolder\\\" + $env:ORRYN_APP)")
            .env("ORRYN_APP", id)
            .status()
            .is_ok_and(|status| status.success());
        if !started {
            return Err("That app could not be opened".into());
        }
        let asked = Instant::now();
        loop {
            let front = unsafe { GetForegroundWindow() };
            if matches(front, name) && owner(front) != std::process::id() {
                break;
            }
            if asked.elapsed() > OPENING {
                return Err("The app did not come to the front".into());
            }
            if let Some(window) = windows_open()
                .into_iter()
                .find(|window| matches(*window, name))
            {
                raise(window);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
    if !link.is_empty() {
        combination("t", &[json!("ctrl")])?;
        std::thread::sleep(Duration::from_millis(400));
        write(link);
        key(VK_RETURN);
    }
    arrived(read)
}

fn ensure(id: &str) -> Result<HWND, String> {
    let front = unsafe { GetForegroundWindow() };
    if identity(front).0 == id {
        return Ok(front);
    }
    let used = USED.lock().clone();
    if owner(front) == std::process::id()
        && let Some((known, window, pid)) = used
        && known == id
    {
        let window = HWND(window as *mut _);
        if owner(window) == pid && raise(window) {
            return Ok(window);
        }
    }
    Err("A different app is in front now".into())
}

fn within(inner: &RECT, outer: &RECT) -> bool {
    inner.left >= outer.left - 1
        && inner.top >= outer.top - 1
        && inner.right <= outer.right + 1
        && inner.bottom <= outer.bottom + 1
}

struct Found {
    element: IUIAutomationElement,
    kind: &'static str,
    label: String,
    value: String,
    tag: String,
    place: RECT,
}

fn toggled(element: &IUIAutomationElement) -> Option<bool> {
    unsafe {
        element
            .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
            .and_then(|pattern| pattern.CurrentToggleState())
            .ok()
            .map(|state| state == ToggleState_On)
    }
}

fn menu(pid: u32) -> Option<HWND> {
    let menu = unsafe { FindWindowW(w!("#32768"), None) }.ok()?;
    (owner(menu) == pid && unsafe { IsWindowVisible(menu) }.as_bool()).then_some(menu)
}

fn gathered(window: HWND) -> Result<Vec<Found>, String> {
    let automation = automation()?;
    let elements = unsafe {
        let root = automation.ElementFromHandle(window).map_err(said)?;
        let cache = automation.CreateCacheRequest().map_err(said)?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_IsPasswordPropertyId,
            UIA_IsOffscreenPropertyId,
            UIA_IsEnabledPropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_AutomationIdPropertyId,
        ] {
            cache.AddProperty(property).map_err(said)?;
        }
        let all = automation.ControlViewCondition().map_err(said)?;
        root.FindAllBuildCache(TreeScope_Descendants, &all, &cache)
            .map_err(said)?
    };
    let count = unsafe { elements.Length() }.unwrap_or_default();
    let started = Instant::now();
    let mut found: Vec<Found> = Vec::new();
    for at in 0..count {
        if found.len() >= MOST || started.elapsed() > READING {
            break;
        }
        let Ok(element) = (unsafe { elements.GetElement(at) }) else {
            continue;
        };
        let (kind, name, secret, hidden, place, tag) = unsafe {
            (
                element.CachedControlType().unwrap_or_default(),
                element.CachedName().unwrap_or_default().to_string(),
                element.CachedIsPassword().is_ok_and(|yes| yes.as_bool()),
                element.CachedIsOffscreen().is_ok_and(|yes| yes.as_bool())
                    || element.CachedIsEnabled().is_ok_and(|yes| !yes.as_bool()),
                element.CachedBoundingRectangle().unwrap_or_default(),
                element.CachedAutomationId().unwrap_or_default().to_string(),
            )
        };
        if hidden || place.right <= place.left || place.bottom <= place.top {
            continue;
        }
        let label = clean(&name);
        let writable = || unsafe {
            element
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|pattern| pattern.CurrentIsReadOnly())
                .is_ok_and(|locked| !locked.as_bool())
        };
        let switch = (kind == UIA_CheckBoxControlTypeId || kind == UIA_ButtonControlTypeId)
            .then(|| toggled(&element))
            .flatten();
        let kind = if kind == UIA_TextControlTypeId {
            "text"
        } else if kind == UIA_EditControlTypeId || kind == UIA_DocumentControlTypeId && writable() {
            if secret { "password" } else { "field" }
        } else if let Some(on) = switch {
            if on { "on" } else { "off" }
        } else if [
            UIA_ButtonControlTypeId,
            UIA_HyperlinkControlTypeId,
            UIA_ListItemControlTypeId,
            UIA_MenuItemControlTypeId,
            UIA_TabItemControlTypeId,
            UIA_TreeItemControlTypeId,
            UIA_DataItemControlTypeId,
            UIA_ComboBoxControlTypeId,
            UIA_RadioButtonControlTypeId,
            UIA_SplitButtonControlTypeId,
        ]
        .contains(&kind)
        {
            "button"
        } else {
            continue;
        };
        if kind == "text" {
            if label.is_empty() {
                continue;
            }
            if let Some(outer) = found
                .iter_mut()
                .rev()
                .find(|outer| outer.kind != "text" && within(&place, &outer.place))
            {
                if outer.label.is_empty() {
                    outer.label = label;
                }
                continue;
            }
        }
        let value = if kind == "field" {
            unsafe {
                element
                    .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                    .and_then(|pattern| pattern.CurrentValue())
                    .map(|value| clean(&value.to_string()))
                    .unwrap_or_default()
            }
        } else {
            String::new()
        };
        found.push(Found {
            element,
            kind,
            label,
            value,
            tag,
            place,
        });
    }
    Ok(found)
}

fn read(patient: bool) -> Result<Value, String> {
    let window = unsafe { GetForegroundWindow() };
    let (id, name) = identity(window);
    if window.is_invalid() {
        return Err("The screen could not be read".into());
    }
    if owner(window) == std::process::id() {
        return Ok(json!({ "id": id, "name": name, "items": [] }));
    }
    *USED.lock() = Some((id.clone(), window.0 as isize, owner(window)));
    let started = Instant::now();
    let shown = menu(owner(window)).unwrap_or(window);
    let found = loop {
        let found = gathered(shown)?;
        if !patient || found.len() >= 6 || started.elapsed() > READING {
            break found;
        }
        std::thread::sleep(Duration::from_millis(300));
    };
    let whole = frame(window).ok();
    let items: Vec<Value> = found.iter().map(|item| told(item, whole)).collect();
    SEEN.lock().0 = found
        .into_iter()
        .map(|item| Seen {
            edit: item.kind == "field",
            secret: item.kind == "password",
            element: item.element,
            label: item.label,
        })
        .collect();
    Ok(marked(json!({ "id": id, "name": name, "items": items })))
}

fn after() -> Result<Value, String> {
    settled(|| read(false))
}

fn stroke(key: VIRTUAL_KEY, unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    moved(false);
    std::thread::sleep(Duration::from_millis(15));
}

fn chord(held: &[VIRTUAL_KEY], code: VIRTUAL_KEY) {
    if code == VK_ESCAPE {
        moved(true);
    }
    let down = held.iter().chain([&code]).map(|code| stroke(*code, 0, KEYBD_EVENT_FLAGS(0)));
    let up = [&code].into_iter().chain(held.iter().rev()).map(|code| stroke(*code, 0, KEYEVENTF_KEYUP));
    send(&down.chain(up).collect::<Vec<_>>());
}

fn key(code: VIRTUAL_KEY) {
    chord(&[], code);
}

fn shortcut(letter: u8) {
    chord(&[VK_CONTROL], VIRTUAL_KEY(letter.into()));
}

fn combination(name: &str, held: &[Value]) -> Result<(), String> {
    const NAMED: &[(&str, VIRTUAL_KEY)] = &[
        ("enter", VK_RETURN),
        ("tab", VK_TAB),
        ("space", VK_SPACE),
        ("delete", VK_BACK),
        ("escape", VK_ESCAPE),
        ("left", VK_LEFT),
        ("right", VK_RIGHT),
        ("up", VK_UP),
        ("down", VK_DOWN),
        ("page_up", VK_PRIOR),
        ("page_down", VK_NEXT),
        ("home", VK_HOME),
        ("end", VK_END),
    ];
    let mut held: Vec<VIRTUAL_KEY> = held
        .iter()
        .filter_map(|part| match part.as_str()? {
            "cmd" | "ctrl" => Some(VK_CONTROL),
            "alt" => Some(VK_MENU),
            "shift" => Some(VK_SHIFT),
            "win" => Some(VK_LWIN),
            _ => None,
        })
        .collect();
    let numbered = name.strip_prefix('f').and_then(|number| number.parse::<u16>().ok()).filter(|at| (1..=12).contains(at));
    let known = NAMED.iter().find(|(known, _)| *known == name).map(|(_, code)| *code);
    if let Some(code) = known.or(numbered.map(|at| VIRTUAL_KEY(VK_F1.0 + at - 1))) {
        chord(&held, code);
        return Ok(());
    }
    let letter = name.chars().next().ok_or("That key is not supported")?;
    if held.iter().all(|part| *part == VK_SHIFT) {
        let upper = !held.is_empty();
        write(&if upper { letter.to_uppercase().to_string() } else { letter.to_string() });
        return Ok(());
    }
    let mut units = [0u16; 2];
    let unit = letter.encode_utf16(&mut units)[0];
    let found = unsafe { VkKeyScanW(unit) };
    let code = if found >= 0 {
        if found & 0x100 != 0 && !held.contains(&VK_SHIFT) {
            held.push(VK_SHIFT);
        }
        found as u16 & 0xff
    } else if letter.is_ascii_alphanumeric() {
        letter.to_ascii_uppercase() as u16
    } else {
        return Err("That key is not on this keyboard".into());
    };
    chord(&held, VIRTUAL_KEY(code));
    Ok(())
}

pub fn idle() -> Duration {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let read = unsafe { GetLastInputInfo(&mut last) }.as_bool();
    let passed = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
    if read { Duration::from_millis(passed.into()) } else { Duration::MAX }
}

pub fn escape_down() -> bool {
    let state = unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) };
    state < 0
}

fn frame(window: HWND) -> Result<RECT, String> {
    let mut place = RECT::default();
    unsafe { GetWindowRect(window, &mut place) }.map_err(said)?;
    if place.right > place.left && place.bottom > place.top {
        Ok(place)
    } else {
        Err("That app has no open window".into())
    }
}

fn share(whole: &RECT, inner: &RECT) -> [i32; 4] {
    let part = |value: i32, whole: i32| (i64::from(value) * 1000 / i64::from(whole)) as i32;
    let (wide, high) = (whole.right - whole.left, whole.bottom - whole.top);
    [
        part(inner.left - whole.left, wide),
        part(inner.top - whole.top, high),
        part(inner.right - inner.left, wide),
        part(inner.bottom - inner.top, high),
    ]
}

fn at(whole: &RECT, x: f64, y: f64) -> POINT {
    let part = |start: i32, end: i32, share: f64| start + (f64::from(end - start) * share / 1000.0) as i32;
    POINT { x: part(whole.left, whole.right, x), y: part(whole.top, whole.bottom, y) }
}

fn belongs(window: HWND, at: POINT) -> Result<POINT, String> {
    let hit = unsafe { WindowFromPoint(at) };
    if unsafe { GetAncestor(hit, GA_ROOT) } == window || owner(hit) == owner(window) {
        Ok(at)
    } else {
        Err("Something else covers that place".into())
    }
}

pub fn arrange(how: &str) -> Result<bool, String> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() || owner(window) == std::process::id() {
        return Err("Bring the window to move to the front first".into());
    }
    let show = match how {
        "minimize" => Some(SW_MINIMIZE),
        "full" => Some(SW_MAXIMIZE),
        _ => None,
    };
    if let Some(show) = show {
        let _ = unsafe { ShowWindow(window, show) };
        return Ok(true);
    }
    let mut room = RECT::default();
    unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut room).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .map_err(said)?;
        let _ = ShowWindow(window, SW_RESTORE);
    }
    let (wide, high) = (room.right - room.left, room.bottom - room.top);
    let (x, y, wide, high) = match how {
        "left" => (room.left, room.top, wide / 2, high),
        "right" => (room.left + wide / 2, room.top, wide / 2, high),
        _ => (room.left + wide * 15 / 100, room.top + high / 10, wide * 7 / 10, high * 8 / 10),
    };
    Ok(unsafe { SetWindowPos(window, None, x, y, wide, high, SWP_NOZORDER) }.is_ok())
}

pub fn media_key(action: &str) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
    };
    key(match action {
        "play" | "pause" => VK_MEDIA_PLAY_PAUSE,
        "next" => VK_MEDIA_NEXT_TRACK,
        "previous" => VK_MEDIA_PREV_TRACK,
        _ => return false,
    });
    true
}

fn write(text: &str) {
    for unit in text.encode_utf16() {
        send(&[
            stroke(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE),
            stroke(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ]);
    }
}

pub fn insert(text: &str) -> bool {
    write(text);
    true
}

fn button(flags: MOUSE_EVENT_FLAGS, turn: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: turn as u32,
                ..Default::default()
            },
        },
    }
}

fn point(at: POINT) {
    let _ = unsafe { SetCursorPos(at.x, at.y) };
    moved(false);
    std::thread::sleep(Duration::from_millis(12));
}

fn wheel(place: POINT, across: i32, down: i32) {
    point(place);
    for _ in 0..5 {
        if down != 0 {
            send(&[button(MOUSEEVENTF_WHEEL, -down * NOTCH)]);
        }
        if across != 0 {
            send(&[button(MOUSEEVENTF_HWHEEL, across * NOTCH)]);
        }
    }
}

fn grab(at: POINT) {
    point(at);
    send(&[button(MOUSEEVENTF_LEFTDOWN, 0)]);
    std::thread::sleep(HOLD);
}

fn glide(from: POINT, to: POINT, parts: i32) {
    for part in 1..=parts {
        point(POINT { x: from.x + (to.x - from.x) * part / parts, y: from.y + (to.y - from.y) * part / parts });
    }
    std::thread::sleep(HOLD);
}

fn drag(from: POINT, to: POINT) {
    grab(from);
    glide(from, to, 24);
    send(&[button(MOUSEEVENTF_LEFTUP, 0)]);
}

fn carry(from: POINT, here: HWND, name: &str, x: f64, y: f64) -> Result<(), String> {
    let there = window_of(name, here).ok_or_else(|| format!("{name} has no open window"))?;
    let lifted = POINT { x: from.x + LIFT, y: from.y + LIFT };
    grab(from);
    glide(from, lifted, 6);
    let place = if raise(there) {
        frame(there).and_then(|whole| belongs(there, at(&whole, x, y)))
    } else {
        Err(format!("{name} did not come to the front"))
    };
    if let Ok(to) = place {
        glide(lifted, to, 30);
    } else {
        key(VK_ESCAPE);
    }
    send(&[button(MOUSEEVENTF_LEFTUP, 0)]);
    place.map(|_| ())
}

pub fn aim(id: &str, [x, y, wide, high]: [f64; 4]) -> Result<Value, String> {
    let whole = frame(ensure(id)?)?;
    let (from, to) = (at(&whole, x, y), at(&whole, x + wide, y + high));
    let middle = POINT { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
    let (display, room) = display_at(middle)?;
    let (mut dots, mut down) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(display, MDT_EFFECTIVE_DPI, &mut dots, &mut down) };
    let scale = f64::from(dots.max(1)) / 96.0;
    let points = |pixels: i32| f64::from(pixels) / scale;
    Ok(json!({
        "display": display.0 as i64,
        "area": [points(from.x - room.left), points(from.y - room.top), points(to.x - from.x), points(to.y - from.y)],
        "room": [points(room.right - room.left), points(room.bottom - room.top)],
    }))
}

fn display_at(place: POINT) -> Result<(HMONITOR, RECT), String> {
    let display = unsafe { MonitorFromPoint(place, MONITOR_DEFAULTTONEAREST) };
    let mut about = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(display, &mut about) }.as_bool() {
        Ok((display, about.rcMonitor))
    } else {
        Err("That screen could not be found".into())
    }
}

pub fn pointed() -> Option<[f64; 2]> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    Some([f64::from(at.x), f64::from(at.y)])
}

pub fn picture(id: &str, path: &str) -> Result<(), String> {
    let place = if id.is_empty() {
        let mut pointer = POINT::default();
        unsafe { GetCursorPos(&mut pointer) }.map_err(said)?;
        display_at(pointer)?.1
    } else {
        frame(ensure(id)?)?
    };
    let (wide, high) = (place.right - place.left, place.bottom - place.top);
    let mut pixels = vec![0u8; wide as usize * high as usize * 4];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: wide,
            biHeight: -high,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let taken = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, wide, high);
        let before = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, wide, high, Some(screen), place.left, place.top, SRCCOPY).is_ok();
        SelectObject(memory, before);
        let (lines, to) = (high as u32, Some(pixels.as_mut_ptr().cast()));
        let read = GetDIBits(screen, bitmap, 0, lines, to, &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied && read > 0
    };
    if !taken {
        return Err("The picture could not be taken".into());
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    image::save_buffer(path, &pixels, wide as u32, high as u32, image::ExtendedColorType::Rgba8)
        .map_err(|_| "The picture could not be saved".to_string())
}

fn into_focus(text: &str) -> Result<(), String> {
    let focused = unsafe { automation()?.GetFocusedElement() }.map_err(|_| "No field is in use. Tap one first")?;
    if unsafe { focused.CurrentIsPassword() }.is_ok_and(|yes| yes.as_bool()) {
        return Err("Orryn does not type into password fields".into());
    }
    let kind = unsafe { focused.CurrentControlType() }.unwrap_or_default();
    if [UIA_ButtonControlTypeId, UIA_HyperlinkControlTypeId, UIA_CheckBoxControlTypeId].contains(&kind) {
        return Err("No field is in use. Tap one first".into());
    }
    write(text);
    Ok(())
}

pub fn act(id: &str, act: &Value) -> Result<Value, String> {
    let window = if id.is_empty() { unsafe { GetForegroundWindow() } } else { ensure(id)? };
    if window.is_invalid() || owner(window) == std::process::id() {
        return Err("Open an app first".into());
    }
    let word = |key: &str| act[key].as_str().unwrap_or_default();
    let spot = |x: &str, y: &str| {
        let number = |key: &str| act[key].as_f64().unwrap_or(500.0);
        belongs(window, at(&frame(window)?, number(x), number(y)))
    };
    let toward = |way: &str| match way {
        "up" => (0, -1),
        "down" => (0, 1),
        "left" => (-1, 0),
        _ => (1, 0),
    };
    match word("op") {
        "look" => return read(true),
        "touch" => {
            let place = spot("x", "y")?;
            click(RECT { left: place.x, top: place.y, right: place.x, bottom: place.y }, word("how"));
        }
        "key" => combination(word("key"), act["mods"].as_array().map_or(&[], Vec::as_slice))?,
        "write" => into_focus(word("text"))?,
        "go" if word("to") == "back" => chord(&[VK_MENU], VK_LEFT),
        "go" if word("to") == "home" => combination("d", &[json!("win")])?,
        "scroll" => {
            let (across, down) = toward(word("way"));
            wheel(spot("x", "y")?, across, down);
        }
        "swipe" => {
            let (across, down) = toward(word("way"));
            wheel(spot("x", "y")?, -across, -down);
        }
        "drag" => match act["into"]["name"].as_str() {
            Some(into) => {
                let share = |key: &str| act[key].as_f64().unwrap_or(500.0);
                carry(spot("x", "y")?, window, into, share("to_x"), share("to_y"))?;
            }
            None => drag(spot("x", "y")?, spot("to_x", "to_y")?),
        },
        "zoom" => chord(&[VK_CONTROL], if act["closer"] == true { VK_OEM_PLUS } else { VK_OEM_MINUS }),
        _ => return Err("That step is not supported here".into()),
    }
    after()
}

fn click(place: RECT, how: &str) {
    point(POINT { x: (place.left + place.right) / 2, y: (place.top + place.bottom) / 2 });
    let (down, up) = if how == "menu" {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    for _ in 0..if how == "double" { 2 } else { 1 } {
        send(&[button(down, 0), button(up, 0)]);
    }
}

fn chosen(item: usize) -> Result<Seen, String> {
    let seen = SEEN.lock();
    item.checked_sub(1)
        .and_then(|at| seen.0.get(at))
        .map(|found| Seen {
            element: found.element.clone(),
            label: found.label.clone(),
            edit: found.edit,
            secret: found.secret,
        })
        .ok_or_else(|| "There is no item with that number".into())
}

pub fn look() -> Result<Value, String> {
    read(true)
}

pub fn tap(id: &str, item: usize, label: &str, how: &str) -> Result<Value, String> {
    ensure(id)?;
    let found = chosen(item)?;
    let element = &found.element;
    let place = unsafe { element.CurrentBoundingRectangle() }
        .map_err(|_| "The screen changed before the tap".to_string())?;
    let name = clean(
        &unsafe { element.CurrentName() }
            .unwrap_or_default()
            .to_string(),
    );
    if found.label != label || !name.is_empty() && name != label {
        return Err("The screen changed before the tap".into());
    }
    let done = how == "press" && unsafe {
        if found.edit || found.secret {
            element.SetFocus().is_ok()
        } else {
            element
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                .and_then(|pattern| pattern.Invoke())
                .or_else(|_| {
                    element
                        .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                        .and_then(|pattern| pattern.Toggle())
                })
                .or_else(|_| {
                    element
                        .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                            UIA_ExpandCollapsePatternId,
                        )
                        .and_then(|pattern| pattern.Expand())
                })
                .or_else(|_| {
                    element
                        .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            UIA_SelectionItemPatternId,
                        )
                        .and_then(|pattern| pattern.Select())
                })
                .is_ok()
        }
    };
    if !done {
        click(place, how);
    }
    after()
}

pub fn type_text(id: &str, item: usize, text: &str) -> Result<Value, String> {
    ensure(id)?;
    let found = chosen(item)?;
    let element = &found.element;
    if found.secret || unsafe { element.CurrentIsPassword() }.is_ok_and(|yes| yes.as_bool()) {
        return Err("Orryn does not type into password fields".into());
    }
    if !found.edit {
        return Err("That item is not a text field".into());
    }
    let focused = unsafe { element.SetFocus() }.is_ok();
    let pattern =
        unsafe { element.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) };
    let set = pattern.is_ok_and(|pattern| unsafe {
        let _ = pattern.SetValue(&BSTR::from(text));
        std::thread::sleep(Duration::from_millis(150));
        pattern
            .CurrentValue()
            .is_ok_and(|value| clean(&value.to_string()) == clean(text))
    });
    if !set {
        if !focused {
            let place = unsafe { element.CurrentBoundingRectangle() }.map_err(said)?;
            click(place, "press");
        }
        ensure(id)?;
        shortcut(b'A');
        key(VK_DELETE);
        write(text);
    }
    after()
}

fn scrolled(window: HWND, down: bool) -> Result<bool, String> {
    let automation = automation()?;
    unsafe {
        let root = automation.ElementFromHandle(window).map_err(said)?;
        let cache = automation.CreateCacheRequest().map_err(said)?;
        cache
            .AddProperty(UIA_BoundingRectanglePropertyId)
            .map_err(said)?;
        cache.AddPattern(UIA_ScrollPatternId).map_err(said)?;
        let all = automation.ControlViewCondition().map_err(said)?;
        let elements = root
            .FindAllBuildCache(TreeScope_Descendants, &all, &cache)
            .map_err(said)?;
        let mut best: Option<(i64, IUIAutomationScrollPattern)> = None;
        for at in 0..elements.Length().unwrap_or_default() {
            let Ok(element) = elements.GetElement(at) else {
                continue;
            };
            let Ok(pattern) =
                element.GetCachedPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
            else {
                continue;
            };
            if !pattern
                .CurrentVerticallyScrollable()
                .is_ok_and(|yes| yes.as_bool())
            {
                continue;
            }
            let place = element.CachedBoundingRectangle().unwrap_or_default();
            let area = i64::from(place.right - place.left) * i64::from(place.bottom - place.top);
            if best.as_ref().is_none_or(|(most, _)| area > *most) {
                best = Some((area, pattern));
            }
        }
        let amount = if down {
            ScrollAmount_LargeIncrement
        } else {
            ScrollAmount_LargeDecrement
        };
        Ok(best.is_some_and(|(_, pattern)| pattern.Scroll(ScrollAmount_NoAmount, amount).is_ok()))
    }
}

pub fn press(id: &str, name: &str) -> Result<Value, String> {
    let window = ensure(id)?;
    match name {
        "enter" => key(VK_RETURN),
        "scroll_down" | "scroll_up" => {
            let down = name == "scroll_down";
            if !scrolled(window, down).unwrap_or(false) {
                key(if down { VK_NEXT } else { VK_PRIOR });
            }
        }
        _ => return Err("That key is not supported".into()),
    }
    after()
}
