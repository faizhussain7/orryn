use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::Kit;

use super::super::motion::unfold;
use super::super::theme::{Kind, Pal, button, entry, field, icon_button, label, pill, strong};
use super::super::{App, icons};
use super::rows::{group, line, named, pressable};
use crate::house::{About, HouseRule};

const TITLE: &str = "Add a rule";
const NOTE: &str = "A rule holds for every chat and for helpers. A folder you closed also stops commands. On Windows and phones, a command that does not name the folder can still reach it. Heavy steps, such as sending or paying, still ask in an app you allowed.";

#[derive(Default)]
pub struct Form {
    about: About,
    never: bool,
    name: TextEdit,
    problem: String,
}

fn form(app: &mut App) -> &mut Form {
    app.rule.get_or_insert_with(Form::default)
}

impl App {
    fn save_rule(&mut self, tx: &mut Tx) {
        let now = form(self);
        match HouseRule::new(now.about, &now.name.text, !now.never) {
            Ok(rule) => {
                self.rule = None;
                self.change_rules(|house| house.set(rule), tx);
                tx.blur();
            }
            Err(problem) => now.problem = problem,
        }
    }

    fn change_rules(&mut self, change: impl FnOnce(&mut crate::house::House), tx: &mut Tx) {
        {
            let mut state = self.state.write();
            change(&mut state.settings.house);
            state.save_settings();
        }
        self.tap(tx);
        tx.request_poll();
    }
}

fn fields(pal: &Pal, kit: &Kit, now: &Form) -> El {
    let mut kinds = row().w_full().gap(8.0).flex_wrap();
    for about in About::ALL {
        kinds = kinds.child(pill(pal, format!("rule-{}", about.title()), about.title(), now.about == about).on_press(
            move |app: &mut App, tx: &mut Tx| {
                let form = form(app);
                (form.about, form.problem) = (about, String::new());
                app.tap(tx);
            },
        ));
    }
    let mut ways = row().w_full().gap(8.0).flex_wrap();
    for (never, title) in [(false, "Always allow"), (true, "Never")] {
        ways = ways.child(pill(pal, format!("rule-{title}"), title, now.never == never).on_press(move |app: &mut App, tx: &mut Tx| {
            form(app).never = never;
            app.tap(tx);
        }));
    }
    let (title, hint) = match now.about {
        About::Folder => ("Folder", "Documents/Work"),
        About::Site => ("Site", "example.com"),
        About::App => ("Name of the app", "Calendar"),
    };
    let input = entry(&now.name, hint)
        .label(title)
        .on_edit(|app: &mut App| &mut form(app).name)
        .on_submit(|app: &mut App, tx: &mut Tx| app.save_rule(tx))
        .build(kit)
        .key("rule-name");
    let mut body = col()
        .key("rule-form")
        .w_full()
        .padding(16.0)
        .gap(14.0)
        .transition(unfold())
        .child(strong(TITLE, 14.5, pal.text))
        .child(kinds)
        .child(ways)
        .child(named(pal, title, field(pal, &now.name, input).w_full()))
        .child(label(format!("{}.", now.about.means(!now.never)), 12.5, pal.muted).w_full().wrap());
    if !now.problem.is_empty() {
        body = body.child(label(now.problem.clone(), 13.0, pal.danger).w_full().wrap().role("alert"));
    }
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .child(button(pal, "rule-save", "Add", Kind::Primary).on_press(|app: &mut App, tx: &mut Tx| app.save_rule(tx)))
            .child(button(pal, "rule-cancel", "Cancel", Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| {
                app.rule = None;
                tx.blur();
            })),
    )
}

fn one(pal: &Pal, rule: &HouseRule) -> El {
    let gone = rule.clone();
    let remove = icon_button(pal, format!("rule-drop-{}-{}", rule.about.title(), rule.name), &icons::TRASH, "Remove this rule")
        .on_press(move |app: &mut App, tx: &mut Tx| app.change_rules(|house| house.drop(&gone), tx));
    line(pal, rule.name.clone(), rule.about.means(rule.allow), remove)
}

pub fn section(app: &App, pal: &Pal, kit: &Kit) -> El {
    let mut rows: Vec<El> = app.state.read().settings.house.rules().iter().map(|rule| one(pal, rule)).collect();
    rows.push(match &app.rule {
        Some(form) => fields(pal, kit, form),
        None => pressable(
            pal,
            line(pal, TITLE, "Always allow, or never touch, a folder, a site or an app", icon(&icons::PLUS, 18.0).color(pal.accent)),
            TITLE,
        )
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.rule = Some(Form::default());
            tx.focus("rule-name", false);
        }),
    });
    group(pal, "Your rules", NOTE, rows)
}

impl Form {
    pub fn typed(about: About, never: bool, name: &str) -> Self {
        Self { about, never, name: TextEdit::new(name), problem: String::new() }
    }
}
