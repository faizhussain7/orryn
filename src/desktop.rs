use std::sync::OnceLock;

use orryn::ui::{self, App, Tab};
use rune::{AppHandle, MenuItem, Shortcut, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

const APP_ID: &str = "com.mfhapps.orryn";
const SUMMON: &str = "mod+shift+space";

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
            "quit" => handle.quit(),
            _ => {}
        },
        _ => {}
    })
    .map_err(|err| eprintln!("orryn: tray unavailable: {err}"))
    .ok()
}

pub fn run() {
    rune::set_app_id(APP_ID);
    if !rune::is_headless() && !rune::single_instance(APP_ID) {
        return;
    }

    let menus = [
        item("New Chat", "File", "mod+n", |app, tx| app.new_chat(tx)),
        item("Command Palette", "View", "mod+k", |app, tx| {
            app.open_palette(tx)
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
    ];
    let app = menus
        .into_iter()
        .fold(
            rune::App::new(ui::spec())
                .titlebar(rune::Titlebar::new(ui::TITLE_BAR))
                .standard_menus(),
            rune::App::menu_item,
        )
        .global_shortcut(SUMMON, |app, tx| {
            summon();
            app.go(Tab::Chat, tx);
            tx.focus("composer", false);
        });

    let _ = HANDLE.set(app.handle());
    let _tray = (!rune::is_headless()).then(|| tray(app.handle())).flatten();
    app.run();
}
