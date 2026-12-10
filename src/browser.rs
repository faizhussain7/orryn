use std::process::Command;

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Window, WindowBuilder};
use wry::{NewWindowResponse, Rect, WebView, WebViewBuilder};

pub const FLAG: &str = "--browse";

const BAR: f64 = 48.0;

const TOOLBAR: &str = r#"<!doctype html><meta charset="utf-8"><style>
:root{color-scheme:light dark}
body{margin:0;height:48px;display:flex;align-items:center;gap:6px;padding:0 10px;font:13px system-ui;background:Canvas;color:CanvasText;border-bottom:1px solid color-mix(in srgb,CanvasText 18%,transparent);box-sizing:border-box}
button{border:0;background:transparent;color:inherit;font:15px system-ui;min-width:32px;height:30px;border-radius:8px;cursor:pointer}
button:hover{background:color-mix(in srgb,CanvasText 10%,transparent)}
form{flex:1;display:flex}
input{flex:1;height:30px;border-radius:15px;border:1px solid color-mix(in srgb,CanvasText 18%,transparent);padding:0 12px;font:13px system-ui;background:Field;color:FieldText}
</style>
<button title="Back" onclick="send('back')">&#8592;</button>
<button title="Forward" onclick="send('forward')">&#8594;</button>
<button title="Reload" onclick="send('reload')">&#8635;</button>
<form onsubmit="send('go ' + address.value); return false"><input id="address" spellcheck="false" aria-label="Address or search"></form>
<button title="Open in your default browser" onclick="send('external')">&#8599;</button>
<script>
const send = message => window.ipc.postMessage(message);
const show = url => { if (document.activeElement !== address) address.value = url; };
send('ready');
</script>"#;

enum Action {
    Ready,
    Back,
    Forward,
    Reload,
    External,
    Go(String),
    Visit(String),
    Title(String),
}

pub fn spawn(url: &str) -> bool {
    if !web(url) {
        return false;
    }
    std::env::current_exe()
        .and_then(|app| Command::new(app).arg(FLAG).arg(url).spawn())
        .is_ok()
}

fn web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn address(typed: &str) -> String {
    let typed = typed.trim();
    if web(typed) {
        typed.to_string()
    } else if typed.contains('.') && !typed.contains(char::is_whitespace) {
        format!("https://{typed}")
    } else {
        let query: String = typed
            .bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => (b as char).to_string(),
                _ => format!("%{b:02X}"),
            })
            .collect();
        format!("https://duckduckgo.com/?q={query}")
    }
}

fn bounds(window: &Window) -> (Rect, Rect) {
    let size: LogicalSize<f64> = window.inner_size().to_logical(window.scale_factor());
    let bar = Rect {
        position: LogicalPosition::new(0.0, 0.0).into(),
        size: LogicalSize::new(size.width, BAR).into(),
    };
    let page = Rect {
        position: LogicalPosition::new(0.0, BAR).into(),
        size: LogicalSize::new(size.width, (size.height - BAR).max(0.0)).into(),
    };
    (bar, page)
}

#[cfg(target_os = "macos")]
fn edit_menu() -> Option<muda::Menu> {
    use muda::{Menu, PredefinedMenuItem, Submenu};
    let app = Submenu::with_items(
        "Orryn",
        true,
        &[&PredefinedMenuItem::quit(Some("Close Browser"))],
    )
    .ok()?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::select_all(None),
        ],
    )
    .ok()?;
    let menu = Menu::with_items(&[&app, &edit]).ok()?;
    menu.init_for_nsapp();
    Some(menu)
}

pub fn run(url: &str) -> ! {
    let start = address(url);
    let events = EventLoopBuilder::<Action>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Orryn Browser")
        .with_inner_size(LogicalSize::new(1100.0, 760.0))
        .build(&events);
    let Ok(window) = window else {
        std::process::exit(1);
    };
    #[cfg(target_os = "macos")]
    let _menu = edit_menu();
    let (bar_rect, page_rect) = bounds(&window);

    let proxy = events.create_proxy();
    let toolbar = WebViewBuilder::new()
        .with_html(TOOLBAR)
        .with_bounds(bar_rect)
        .with_ipc_handler(move |request| {
            let action = match request.body().as_str() {
                "ready" => Action::Ready,
                "back" => Action::Back,
                "forward" => Action::Forward,
                "reload" => Action::Reload,
                "external" => Action::External,
                other => match other.strip_prefix("go ") {
                    Some(typed) => Action::Go(typed.to_string()),
                    None => return,
                },
            };
            let _ = proxy.send_event(action);
        })
        .build_as_child(&window);

    let visits = events.create_proxy();
    let titles = events.create_proxy();
    let popups = events.create_proxy();
    let page = WebViewBuilder::new()
        .with_url(&start)
        .with_bounds(page_rect)
        .with_navigation_handler(|url| web(&url) || url.starts_with("about:"))
        .with_on_page_load_handler(move |_, url| {
            let _ = visits.send_event(Action::Visit(url));
        })
        .with_document_title_changed_handler(move |title| {
            let _ = titles.send_event(Action::Title(title));
        })
        .with_new_window_req_handler(move |url, _| {
            let _ = popups.send_event(Action::Go(url));
            NewWindowResponse::Deny
        })
        .build_as_child(&window);

    let (Ok(toolbar), Ok(page)) = (toolbar, page) else {
        let _ = open::that_detached(&start);
        std::process::exit(1);
    };
    let mut current = start;

    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => *flow = ControlFlow::Exit,
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            } => {
                let (bar_rect, page_rect) = bounds(&window);
                let _ = toolbar.set_bounds(bar_rect);
                let _ = page.set_bounds(page_rect);
            }
            Event::UserEvent(action) => match action {
                Action::Ready => show(&toolbar, &current),
                Action::Back => {
                    let _ = page.evaluate_script("history.back()");
                }
                Action::Forward => {
                    let _ = page.evaluate_script("history.forward()");
                }
                Action::Reload => {
                    let _ = page.reload();
                }
                Action::External => {
                    let _ = open::that_detached(&current);
                }
                Action::Go(typed) => {
                    let _ = page.load_url(&address(&typed));
                }
                Action::Visit(url) => {
                    current = url;
                    show(&toolbar, &current);
                }
                Action::Title(title) => window.set_title(&title),
            },
            _ => {}
        }
    })
}

fn show(toolbar: &WebView, url: &str) {
    if let Ok(url) = serde_json::to_string(url) {
        let _ = toolbar.evaluate_script(&format!("show({url})"));
    }
}
