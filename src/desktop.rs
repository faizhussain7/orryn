use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use orryn::ui::{self, App, Tab};
use rune::{AppHandle, MenuItem, Shortcut, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

const APP_ID: &str = "com.mfhapps.orryn";
const SUMMON: &str = "mod+shift+space";
const TALK: &str = "alt+shift+space";
const DICTATE: &str = "alt+shift+d";

static HANDLE: OnceLock<AppHandle<App>> = OnceLock::new();

fn item(title: &str, menu: &str, keys: &str, action: fn(&mut App, &mut Tx)) -> MenuItem<App> {
    let item = MenuItem::new(title, action).menu(menu);
    match keys.parse::<Shortcut>() {
        Ok(shortcut) => item.key_equivalent(shortcut),
        Err(_) => item,
    }
}

fn summon() {
    if let Some(handle) = HANDLE.get() {
        handle.show();
        handle.focus();
    }
}

fn tray_icon() -> TrayIcon {
    const SIZE: u32 = 44;
    let template = cfg!(target_os = "macos");
    let color = if template { [0, 0, 0] } else { [229, 164, 70] };
    let pixels = include_bytes!("../assets/tray-mask.bin")
        .iter()
        .flat_map(|&alpha| [color[0], color[1], color[2], alpha])
        .collect();
    TrayIcon::rgba(SIZE, SIZE, pixels).template(template)
}

fn tray(handle: AppHandle<App>) -> Option<Tray> {
    let spec = TraySpec::new(APP_ID, "Orryn", tray_icon())
        .tooltip("Orryn")
        .menu(vec![
            TrayItem::action("open", "Open Orryn"),
            TrayItem::action("new", "New chat"),
            TrayItem::action("talk", "Talk with Orryn"),
            TrayItem::Separator,
            TrayItem::action("quit", "Quit Orryn"),
        ]);
    Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => summon(),
        TrayEvent::Menu(id) => match id.as_str() {
            "open" => summon(),
            "new" => {
                handle.update(|app, tx| app.new_chat(tx));
                summon();
            }
            "talk" => {
                handle.update(|app, tx| app.voice_call(tx));
            }
            "quit" => handle.quit(),
            _ => {}
        },
        _ => {}
    })
    .map_err(|err| eprintln!("orryn: tray unavailable: {err}"))
    .ok()
}

fn files_in(
    args: impl IntoIterator<Item = std::ffi::OsString>,
    folder: Option<&Path>,
) -> Vec<PathBuf> {
    args.into_iter()
        .map(|arg| match folder {
            Some(folder) => folder.join(arg),
            None => PathBuf::from(arg),
        })
        .filter(|path| path.is_file())
        .collect()
}

pub fn run() {
    rune::set_app_id(APP_ID);
    if !rune::is_headless() && !rune::single_instance(APP_ID) {
        return;
    }

    let menus = [
        item("New Chat", "File", "mod+n", |app, tx| app.new_chat(tx)),
        item("Attach File…", "File", "mod+o", |app, tx| {
            app.go(Tab::Chat, tx);
            app.pick_attachment(tx);
        }),
        item("Add Model File…", "File", "mod+shift+o", |app, tx| {
            app.pick_model(tx)
        }),
        item("Export Chat…", "File", "mod+shift+e", |app, tx| {
            app.export_current(tx)
        }),
        item("Delete Chat", "File", "", |app, tx| app.delete_current(tx)),
        item("Show Models Folder", "File", "", |app, tx| {
            if tx.open_path(orryn::paths::models_dir()).is_err() {
                app.say("Could not open the models folder", tx);
            }
        }),
        MenuItem::new("New Chat", |app: &mut App, tx| app.new_chat(tx))
            .id("dock-new-chat")
            .dock(),
        item("All Chats", "View", "mod+shift+h", |app, _| {
            app.show_history()
        }),
        item("Command Palette", "View", "mod+k", |app, tx| {
            app.open_palette(tx)
        }),
        item("Toggle Sidebar", "View", "mod+b", |app, tx| {
            app.toggle_sidebar(tx)
        }),
        item("Chat", "View", "mod+1", |app, tx| app.go(Tab::Chat, tx)),
        item("Models", "View", "mod+2", |app, tx| app.go(Tab::Models, tx)),
        item("Memory Vault", "View", "mod+3", |app, tx| {
            app.go(Tab::Memory, tx)
        }),
        item("Settings", "View", "mod+4", |app, tx| {
            app.go(Tab::Settings, tx)
        }),
        item("Settings…", "File", "mod+comma", |app, tx| {
            app.go(Tab::Settings, tx)
        }),
        item("Check for Updates…", "Help", "", |app, tx| {
            app.check_updates(tx)
        }),
        #[cfg(target_os = "macos")]
        MenuItem::about("About Orryn", |_: &mut App, _| {
            let _ = rune::AboutPanel::new()
                .build("")
                .credits("Runs AI models on this Mac, or in the cloud if you choose. Made by MFH Apps.")
                .show();
        }),
    ];
    let app = menus
        .into_iter()
        .fold(
            rune::App::new(ui::spec())
                .settle_ready(std::time::Duration::from_secs(5), ui::App::pictures_shown)
                .titlebar(rune::Titlebar::new(ui::TITLE_BAR))
                .standard_menus(),
            rune::App::menu_item,
        )
        .global_shortcut(SUMMON, |app, tx| {
            summon();
            app.go(Tab::Chat, tx);
            tx.focus("composer", false);
        })
        .global_shortcut_hold(TALK, |app, event, tx| {
            app.voice_hold(event.phase == rune::ShortcutPhase::Pressed, tx);
        })
        .global_shortcut_hold(DICTATE, |app, event, tx| {
            app.voice_dictate(event.phase == rune::ShortcutPhase::Pressed, tx);
        })
        .on_open_files(|app, paths, tx| app.attach_files(paths, tx))
        .on_open_args(|app: &mut App, launch, tx| {
            summon();
            let paths = files_in(launch.args, launch.cwd.as_deref());
            if !paths.is_empty() {
                app.attach_files(&paths, tx);
            }
        })
        .on_quit(|app: &mut App, _| {
            app.leaving();
            orryn::platform::jobs::stop_all();
            orryn::llm::graphics::settled();
        })
        .on_placement(|app, placement, tx| {
            app.window_placed(placement, tx);
            false
        });
    let app = match ui::saved_frame().filter(|_| !rune::is_headless()) {
        Some(frame) => app.window_placement(frame),
        None => app,
    };

    let mut app = app;
    if !rune::is_headless() {
        let _ = ui::panel::PANEL.set(app.overlay(ui::panel::spec(), ui::panel::Panel::default()));
        let _ = ui::panel::APP.set(app.handle());
        let _ = ui::work::BAR.set(app.overlay(ui::work::bar(), ui::work::Bar::default()));
        let _ = ui::work::SKY.set(app.overlay(ui::work::sky(), ui::work::Sky::default()));
        orryn::screen::show::painted_by(ui::work::refresh);
        app.handle().update(|app, _| app.voice.panel = true);
    }
    let _ = HANDLE.set(app.handle());
    let _ = ui::SUMMON.set(summon);
    let _tray = (!rune::is_headless()).then(|| tray(app.handle())).flatten();
    let opened = files_in(std::env::args_os().skip(1), None);
    if cfg!(target_os = "windows") && !rune::is_headless() && !opened.is_empty() {
        app.handle()
            .update(move |app, tx| app.attach_files(&opened, tx));
    }
    app.run();
}
