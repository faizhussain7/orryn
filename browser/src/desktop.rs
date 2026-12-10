use std::rc::Rc;

use dpi::PhysicalSize;
use orrynbrowser::browser::{Browser, Host, Setup};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use servo::{
    ClipboardAction, Cursor, EventLoopWaker, InputEvent, Key, Modifiers, MouseButton, NamedKey,
    WindowRenderingContext,
};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey as WinitNamed};
use winit::window::{CursorIcon, Window, WindowId};

#[derive(Debug)]
enum Signal {
    Spin,
    Close,
}

struct Waker(EventLoopProxy<Signal>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(Self(self.0.clone()))
    }

    fn wake(&self) {
        let _ = self.0.send_event(Signal::Spin);
    }
}

struct Shell {
    window: Rc<Window>,
    proxy: EventLoopProxy<Signal>,
}

impl Host for Shell {
    fn redraw(&self) {
        self.window.request_redraw();
    }

    fn title(&self, title: &str) {
        self.window.set_title(title);
    }

    fn keyboard(&self, _: bool) {}

    fn external(&self, url: &str) {
        let _ = open::that_detached(url);
    }

    fn share(&self, url: &str) {
        self.copy(url);
    }

    fn copy(&self, text: &str) {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let tool = if cfg!(target_os = "macos") {
            "pbcopy"
        } else if cfg!(windows) {
            "clip"
        } else {
            "wl-copy"
        };
        let Ok(mut child) = Command::new(tool).stdin(Stdio::piped()).spawn() else {
            return;
        };
        if let Some(mut input) = child.stdin.take() {
            let _ = input.write_all(text.as_bytes());
        }
        let _ = child.wait();
    }

    fn paste(&self) -> String {
        let (tool, arguments): (&str, &[&str]) = if cfg!(target_os = "macos") {
            ("pbpaste", &[])
        } else if cfg!(windows) {
            ("powershell", &["-NoProfile", "-Command", "Get-Clipboard"])
        } else {
            ("wl-paste", &["-n"])
        };
        std::process::Command::new(tool)
            .args(arguments)
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default()
    }

    fn fullscreen(&self, on: bool) {
        self.window
            .set_fullscreen(on.then_some(winit::window::Fullscreen::Borderless(None)));
    }

    fn private_window(&self) {
        if let Ok(program) = std::env::current_exe() {
            let _ = std::process::Command::new(program).arg("--private").spawn();
        }
    }

    fn close(&self) {
        let _ = self.proxy.send_event(Signal::Close);
    }

    fn cursor(&self, cursor: Cursor) {
        let icon = match cursor {
            Cursor::Pointer => CursorIcon::Pointer,
            Cursor::Text => CursorIcon::Text,
            Cursor::Grab => CursorIcon::Grab,
            Cursor::Grabbing => CursorIcon::Grabbing,
            Cursor::Wait => CursorIcon::Wait,
            _ => CursorIcon::Default,
        };
        self.window.set_cursor(icon);
    }
}

struct App {
    private: bool,
    url: String,
    proxy: EventLoopProxy<Signal>,
    running: Option<(Rc<Window>, Rc<Browser>)>,
    modifiers: ModifiersState,
    pointer: (f32, f32),
}

fn named(key: WinitNamed) -> Option<Key> {
    Some(Key::Named(match key {
        WinitNamed::Enter => NamedKey::Enter,
        WinitNamed::Backspace => NamedKey::Backspace,
        WinitNamed::Delete => NamedKey::Delete,
        WinitNamed::Tab => NamedKey::Tab,
        WinitNamed::Escape => NamedKey::Escape,
        WinitNamed::ArrowLeft => NamedKey::ArrowLeft,
        WinitNamed::ArrowRight => NamedKey::ArrowRight,
        WinitNamed::ArrowUp => NamedKey::ArrowUp,
        WinitNamed::ArrowDown => NamedKey::ArrowDown,
        WinitNamed::Home => NamedKey::Home,
        WinitNamed::End => NamedKey::End,
        WinitNamed::PageUp => NamedKey::PageUp,
        WinitNamed::PageDown => NamedKey::PageDown,
        WinitNamed::Shift => NamedKey::Shift,
        WinitNamed::Control => NamedKey::Control,
        WinitNamed::Alt => NamedKey::Alt,
        WinitNamed::Super => NamedKey::Meta,
        WinitNamed::Space => return Some(Key::Character(" ".into())),
        _ => return None,
    }))
}

impl App {
    fn modifiers(&self) -> Modifiers {
        let mut modifiers = Modifiers::empty();
        modifiers.set(Modifiers::SHIFT, self.modifiers.shift_key());
        modifiers.set(Modifiers::CONTROL, self.modifiers.control_key());
        modifiers.set(Modifiers::ALT, self.modifiers.alt_key());
        modifiers.set(Modifiers::META, self.modifiers.super_key());
        modifiers
    }

    fn shortcut(&self, browser: &Browser, key: &str) -> bool {
        match key {
            "t" => browser.open_tab(),
            "w" => browser.close_current(),
            "l" => browser.focus_address(),
            "r" => browser.reload(),
            "d" => browser.bookmark(),
            "y" => browser.show_panel("history"),
            "b" => browser.show_panel("bookmarks"),
            "," => browser.show_panel("settings"),
            "[" => {
                browser.back();
            }
            "]" => browser.forward(),
            "+" | "=" => browser.zoom_by(1),
            "-" => browser.zoom_by(-1),
            "0" => browser.zoom_by(0),
            "c" => browser.send(InputEvent::EditingAction(ClipboardAction::Copy)),
            "x" => browser.send(InputEvent::EditingAction(ClipboardAction::Cut)),
            "v" => browser.send(InputEvent::EditingAction(ClipboardAction::Paste)),
            _ => return false,
        }
        true
    }
}

impl ApplicationHandler<Signal> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("Orryn Browser")
            .with_inner_size(winit::dpi::LogicalSize::new(1180.0, 800.0));
        let Ok(window) = event_loop.create_window(attributes) else {
            event_loop.exit();
            return;
        };
        let window = Rc::new(window);
        let size = window.inner_size();
        let size = PhysicalSize::new(size.width, size.height);
        let context = event_loop
            .display_handle()
            .ok()
            .zip(window.window_handle().ok())
            .and_then(|(display, handle)| WindowRenderingContext::new(display, handle, size).ok());
        let Some(context) = context else {
            let _ = open::that_detached(&self.url);
            event_loop.exit();
            return;
        };
        let data = dirs::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("Orryn")
            .join("browser");
        let browser = Browser::new(Setup {
            window: Rc::new(context),
            size,
            scale: window.scale_factor() as f32,
            dark: window.theme() == Some(winit::window::Theme::Dark),
            data: &data,
            url: &self.url,
            private: self.private,
            waker: Box::new(Waker(self.proxy.clone())),
            host: Rc::new(Shell {
                window: window.clone(),
                proxy: self.proxy.clone(),
            }),
        });
        self.running = Some((window, browser));
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, signal: Signal) {
        match signal {
            Signal::Close => event_loop.exit(),
            Signal::Spin => {
                if let Some((_, browser)) = &self.running {
                    browser.spin();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some((window, browser)) = self.running.clone() else {
            return;
        };
        browser.spin();
        let (x, y) = self.pointer;
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => browser.paint(),
            WindowEvent::Resized(size) => browser.resize(
                PhysicalSize::new(size.width, size.height),
                window.scale_factor() as f32,
            ),
            WindowEvent::ThemeChanged(theme) => {
                browser.set_dark(theme == winit::window::Theme::Dark)
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = (position.x as f32, position.y as f32);
                browser.mouse_move(self.pointer.0, self.pointer.1);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    winit::event::MouseButton::Left => MouseButton::Primary,
                    winit::event::MouseButton::Right => MouseButton::Secondary,
                    winit::event::MouseButton::Middle => MouseButton::Auxiliary,
                    winit::event::MouseButton::Back => {
                        if state == ElementState::Pressed {
                            browser.back();
                        }
                        return;
                    }
                    winit::event::MouseButton::Forward => {
                        if state == ElementState::Pressed {
                            browser.forward();
                        }
                        return;
                    }
                    winit::event::MouseButton::Other(_) => return,
                };
                browser.mouse_button(button, state == ElementState::Pressed, x, y);
            }
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(dx, dy) => {
                    browser.wheel(f64::from(dx) * 76.0, f64::from(dy) * 76.0, true, x, y)
                }
                MouseScrollDelta::PixelDelta(delta) => browser.wheel(delta.x, delta.y, false, x, y),
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let down = event.state == ElementState::Pressed;
                let command = if cfg!(target_os = "macos") {
                    self.modifiers.super_key()
                } else {
                    self.modifiers.control_key()
                };
                if command
                    && down
                    && let WinitKey::Character(text) = &event.logical_key
                    && self.shortcut(&browser, &text.to_lowercase())
                {
                    return;
                }
                let key = match &event.logical_key {
                    WinitKey::Named(key) => named(*key),
                    WinitKey::Character(text) => Some(Key::Character(text.to_string())),
                    _ => None,
                };
                if let Some(key) = key {
                    browser.key(key, down, self.modifiers(), event.repeat);
                }
            }
            _ => {}
        }
    }
}

pub fn run(url: &str, private: bool) {
    let Ok(event_loop) = EventLoop::<Signal>::with_user_event().build() else {
        return;
    };
    let mut app = App {
        url: url.to_string(),
        private,
        proxy: event_loop.create_proxy(),
        running: None,
        modifiers: ModifiersState::empty(),
        pointer: (0.0, 0.0),
    };
    let _ = event_loop.run_app(&mut app);
    if let Some((_, browser)) = app.running.take() {
        browser.shutdown();
    }
}
