use std::sync::Once;
use std::sync::mpsc::channel;
use std::time::Duration;

use parking_lot::Mutex;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CreateFontW, CreatePen, CreateSolidBrush, DEFAULT_CHARSET, DT_CENTER, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FW_MEDIUM, FillRect, GetDC, GetDeviceCaps, GetStockObject,
    GetTextExtentPoint32W, HDC, HFONT, LOGPIXELSY, NULL_BRUSH, PAINTSTRUCT, PS_INSIDEFRAME, ReleaseDC, RoundRect,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW, GetWindowLongPtrW,
    GetWindowTextW, LWA_ALPHA, LWA_COLORKEY, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SPI_GETWORKAREA,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
    SetWindowLongPtrW, ShowWindow, SystemParametersInfoW, WDA_EXCLUDEFROMCAPTURE, WM_CLOSE, WM_DESTROY, WM_PAINT,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{HSTRING, w};

const AMBER: COLORREF = COLORREF(0x46_A4_E5);
const NIGHT: COLORREF = COLORREF(0x10_12_14);
const PAPER: COLORREF = COLORREF(0xE6_EF_F4);
const CLEAR: COLORREF = COLORREF(0x01_02_03);
const RING: isize = 1;
const CARD: isize = 2;
const WORKING: &str = "Orryn is working. Press Esc twice to stop";

static PILL: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static MARKS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

fn font(canvas: HDC) -> (HFONT, i32) {
    let dots = unsafe { GetDeviceCaps(Some(canvas), LOGPIXELSY) }.max(96);
    let font = unsafe {
        CreateFontW(
            -(10 * dots / 72),
            0,
            0,
            0,
            FW_MEDIUM.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            Default::default(),
            Default::default(),
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    };
    (font, dots)
}

fn measured(text: &str) -> (i32, i32, i32) {
    let words: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    unsafe {
        let screen = GetDC(None);
        let (font, dots) = font(screen);
        let before = SelectObject(screen, font.into());
        let _ = GetTextExtentPoint32W(screen, &words, &mut size);
        SelectObject(screen, before);
        let _ = DeleteObject(font.into());
        ReleaseDC(None, screen);
        (size.cx + dots / 3, size.cy + dots / 6, dots)
    }
}

unsafe fn paint(window: HWND) {
    unsafe {
        let ring = GetWindowLongPtrW(window, GWLP_USERDATA) == RING;
        let mut area = RECT::default();
        let _ = GetClientRect(window, &mut area);
        let mut state = PAINTSTRUCT::default();
        let canvas = BeginPaint(window, &mut state);
        let ground = CreateSolidBrush(if ring { CLEAR } else { NIGHT });
        FillRect(canvas, &area, ground);
        let _ = DeleteObject(ground.into());
        if ring {
            let pen = CreatePen(PS_INSIDEFRAME, 4, AMBER);
            let (pen_before, brush_before) =
                (SelectObject(canvas, pen.into()), SelectObject(canvas, GetStockObject(NULL_BRUSH)));
            let _ = RoundRect(canvas, 0, 0, area.right, area.bottom, 18, 18);
            SelectObject(canvas, pen_before);
            SelectObject(canvas, brush_before);
            let _ = DeleteObject(pen.into());
        } else {
            let mut text = [0u16; 256];
            let length = GetWindowTextW(window, &mut text).max(0) as usize;
            let (font, _) = font(canvas);
            let before = SelectObject(canvas, font.into());
            SetBkMode(canvas, TRANSPARENT);
            SetTextColor(canvas, PAPER);
            DrawTextW(canvas, &mut text[..length], &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(canvas, before);
            let _ = DeleteObject(font.into());
        }
        let _ = EndPaint(window, &state);
    }
}

unsafe extern "system" fn behave(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_PAINT => paint(window),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(window, message, wide, long),
        }
    }
    LRESULT(0)
}

fn made(kind: isize, place: RECT, text: &str) -> windows::core::Result<HWND> {
    static CLASS: Once = Once::new();
    unsafe {
        let own = GetModuleHandleW(None)?.into();
        CLASS.call_once(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(behave),
                hInstance: own,
                lpszClassName: w!("OrrynOverlay"),
                ..Default::default()
            });
        });
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("OrrynOverlay"),
            &HSTRING::from(text),
            WS_POPUP,
            place.left,
            place.top,
            place.right - place.left,
            place.bottom - place.top,
            None,
            None,
            Some(own),
            None,
        )?;
        SetWindowLongPtrW(window, GWLP_USERDATA, kind);
        let how = if kind == RING { LWA_COLORKEY } else { LWA_ALPHA };
        let _ = SetLayeredWindowAttributes(window, CLEAR, 245, how);
        let _ = SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
        if kind == CARD {
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const round).cast(),
                size_of_val(&round) as u32,
            );
        }
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        Ok(window)
    }
}

fn show(kind: isize, place: RECT, text: &str) -> Option<isize> {
    let text = text.to_string();
    let (tell, shown) = channel();
    std::thread::Builder::new()
        .name("orryn-overlay".into())
        .spawn(move || {
            let Ok(window) = made(kind, place, &text) else {
                return;
            };
            let _ = tell.send(window.0 as isize);
            let mut message = MSG::default();
            while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
        })
        .ok()?;
    shown.recv_timeout(Duration::from_secs(2)).ok()
}

fn hide(windows: &mut Vec<isize>) {
    for window in windows.drain(..) {
        let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn room() -> RECT {
    let mut room = RECT::default();
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut room).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    room
}

fn card(left: i32, top: i32, wide: i32, high: i32) -> RECT {
    RECT { left, top, right: left + wide, bottom: top + high }
}

pub fn pill(on: bool) {
    let mut shown = PILL.lock();
    hide(&mut shown);
    if on {
        let (room, (wide, high, dots)) = (room(), measured(WORKING));
        let place = card((room.left + room.right - wide) / 2, room.bottom - high - dots / 4, wide, high);
        shown.extend(show(CARD, place, WORKING));
    }
}

pub fn mark(place: Option<(f64, f64, f64, f64)>, say: &str) {
    const AROUND: i32 = 8;
    let mut shown = MARKS.lock();
    hide(&mut shown);
    let Some((x, y, wide, high)) = place else {
        return;
    };
    let ring = card(
        x as i32 - AROUND,
        y as i32 - AROUND,
        wide as i32 + AROUND * 2,
        high as i32 + AROUND * 2,
    );
    shown.extend(show(RING, ring, ""));
    if say.is_empty() {
        return;
    }
    let (room, (wide, high, dots)) = (room(), measured(say));
    let gap = dots / 10;
    let most = (room.right - wide - gap).max(room.left + gap);
    let left = ((ring.left + ring.right - wide) / 2).clamp(room.left + gap, most);
    let below = ring.bottom + gap;
    let top = if below + high < room.bottom { below } else { ring.top - gap - high };
    shown.extend(show(CARD, card(left, top, wide, high), say));
}
