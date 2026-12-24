use std::sync::Once;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde_json::{Value, json};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage};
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
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SPI_GETWORKAREA, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_NOZORDER,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursorPos, SetForegroundWindow, SetWindowPos, ShowWindow,
    SystemParametersInfoW,
};
use windows::core::{BOOL, BSTR, PWSTR, w};

use super::desktop::{marked, settled};
use super::windows::powershell;

const OPENING: Duration = Duration::from_secs(12);
const READING: Duration = Duration::from_secs(4);
const MOST: usize = 90;
const LABEL: usize = 140;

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
    std::thread::sleep(Duration::from_millis(300));
    unsafe { GetForegroundWindow() == window }
}

pub fn open(id: &str, name: &str) -> Result<Value, String> {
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
    read(true)?;
    after()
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
    let items: Vec<Value> = found
        .iter()
        .map(|item| {
            json!({
                "kind": item.kind,
                "label": item.label,
                "value": item.value,
                "tap": item.kind != "text",
                "edit": item.kind == "field",
                "tag": item.tag,
            })
        })
        .collect();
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
    std::thread::sleep(Duration::from_millis(15));
}

fn key(code: VIRTUAL_KEY) {
    send(&[
        stroke(code, 0, KEYBD_EVENT_FLAGS(0)),
        stroke(code, 0, KEYEVENTF_KEYUP),
    ]);
}

fn shortcut(letter: u8) {
    let letter = VIRTUAL_KEY(letter.into());
    send(&[
        stroke(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)),
        stroke(letter, 0, KEYBD_EVENT_FLAGS(0)),
        stroke(letter, 0, KEYEVENTF_KEYUP),
        stroke(VK_CONTROL, 0, KEYEVENTF_KEYUP),
    ]);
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
        "back" => VK_MEDIA_PREV_TRACK,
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

fn click(place: RECT, how: &str) {
    let _ = unsafe {
        SetCursorPos(
            (place.left + place.right) / 2,
            (place.top + place.bottom) / 2,
        )
    };
    let button = |flags: MOUSE_EVENT_FLAGS| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let (down, up) = if how == "menu" {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    for _ in 0..if how == "double" { 2 } else { 1 } {
        send(&[button(down), button(up)]);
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
        "back" | "escape" => key(VK_ESCAPE),
        "tab" => key(VK_TAB),
        "space" => key(VK_SPACE),
        "left" => key(VK_LEFT),
        "right" => key(VK_RIGHT),
        "up" => key(VK_UP),
        "down" => key(VK_DOWN),
        "copy" => shortcut(b'C'),
        "paste" => shortcut(b'V'),
        "select_all" => shortcut(b'A'),
        "undo" => shortcut(b'Z'),
        "find" => shortcut(b'F'),
        "new" => shortcut(b'N'),
        "save" => shortcut(b'S'),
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
