use rune::{Color, El, Family, col, row};
use rune_kit::Kit;

use super::super::App;
use super::super::bits::{SPACE, TICK, fold, tick};
use super::super::glimpse::Seen;
use super::super::motion::{chevron, unfold};
use super::super::theme::{Kind, Pal, button, label, strong, style};
use super::act;
use crate::files::{Differs, Line, Mark, What};
use crate::genui::GenUiAction;

const SHOWN: usize = 6;
const LISTED: usize = 200;
const LINES: usize = 40;

pub fn head(pal: &Pal, title: String, note: String) -> El {
    col()
        .w_full()
        .gap(2.0)
        .child(strong(title, 16.0, pal.text).w_full().wrap_anywhere())
        .child(label(note, 13.0, pal.muted).w_full().wrap_anywhere())
}

fn code(words: &str, ink: Color) -> El {
    label(words, 12.0, ink).font(style(12.0, 400.0).family(Family::Mono))
}

fn line(pal: &Pal, line: &Line) -> El {
    let (sign, ink, back) = match line.mark {
        Mark::Same => ("", pal.muted, Color::TRANSPARENT),
        Mark::Gone => ("-", pal.danger, pal.danger.alpha(0.1)),
        Mark::New => ("+", pal.success, pal.success.alpha(0.1)),
        Mark::Gap => ("…", pal.muted, Color::TRANSPARENT),
    };
    let words = if line.text.is_empty() { " " } else { line.text.as_str() };
    row()
        .w_full()
        .px(10.0)
        .py(2.0)
        .gap(8.0)
        .fill(back)
        .child(code(sign, ink).w(10.0).shrink())
        .child(code(words, if line.mark == Mark::Same { pal.muted } else { pal.text }).grow(1.0).min_w(0.0).wrap_anywhere())
}

fn difference(pal: &Pal, kit: &Kit, seen: Option<&Seen>, width: f32) -> El {
    let quiet = |words: &str| label(words, 13.0, pal.muted).w_full().wrap_anywhere();
    match seen {
        None => col().w_full().gap(8.0).children([0.9, 0.6].map(|part| rune_kit::Skeleton::new().width((width - TICK - SPACE) * part).height(12.0).build(kit))),
        Some(Seen::Lines(all)) if all.is_empty() => quiet("The words in it are the same"),
        Some(Seen::Lines(all)) => {
            let more = all.len().saturating_sub(LINES);
            let list = col().w_full().py(6.0).fill(pal.bg).border(1.0, pal.border).clip_rounded(12.0).children(all.iter().take(LINES).map(|one| line(pal, one)));
            col().w_full().gap(6.0).child(list).children((more > 0).then(|| quiet(&format!("and {more} more lines"))))
        }
        Some(_) => quiet("This is not a text file, so there are no lines to show"),
    }
}

struct Card<'a> {
    app: &'a App,
    pal: &'a Pal,
    kit: &'a Kit,
    name: &'a str,
    width: f32,
}

impl Card<'_> {
    fn file(&self, one: &Differs, id: &str, on: bool) -> El {
        let Self { app, pal, .. } = *self;
        let word = match one.what {
            What::Made => "New",
            What::Changed => "Changed",
            What::Removed => "Removed",
            What::Folder => "New folder",
        };
        let (under, ink) = if one.clash { ("You changed this one too. Keeping it replaces yours", pal.danger) } else { (word, pal.muted) };
        let sheet = format!("{id}-lines");
        let open = app.picks.get(&sheet).copied().unwrap_or(0) == 1;
        let pick = row()
            .key(format!("{id}-tick"))
            .role("checkbox")
            .label(format!("Keep {}", one.path))
            .checked(on)
            .focusable(true)
            .w(TICK + SPACE)
            .min_h(48.0)
            .center_y()
            .shrink()
            .child(tick(pal, on, false));
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(1.0)
            .child(label(one.path.clone(), 14.5, pal.text).w_full().wrap_anywhere())
            .child(label(under, 13.0, ink).w_full().wrap_anywhere());
        let more = row()
            .key(format!("{id}-more"))
            .role("button")
            .label(format!("What is different in {}", one.path))
            .focusable(true)
            .grow(1.0)
            .min_w(0.0)
            .min_h(48.0)
            .py(4.0)
            .gap(SPACE)
            .center_y()
            .child(words)
            .child(chevron(pal, &sheet, open));
        let line = row()
            .w_full()
            .center_y()
            .child(act(pick, GenUiAction::ToggleCheck(id.to_string())))
            .child(act(more, GenUiAction::SelectTab(sheet.clone(), usize::from(!open))));
        let mut block = col().key(id).w_full().child(line);
        if open {
            let seen = app.difference_in(self.name, &one.path);
            let inside = difference(pal, self.kit, seen.as_deref(), self.width);
            block = block.child(col().key(sheet).w_full().pl(TICK + SPACE).pb(10.0).transition(unfold()).child(inside));
        }
        block
    }
}

fn folder(from: &str) -> &str {
    from.rsplit('/').next().unwrap_or(from)
}

pub fn view(app: &App, pal: &Pal, kit: &Kit, (name, from, files, over): (&str, &str, &[Differs], bool), key: &str, width: f32) -> El {
    let title = format!("Trial of {}", folder(from));
    if over {
        return head(pal, title, "The copy is gone. Your files stayed as they were".into());
    }
    let place = format!("{key}-all");
    let open = app.picks.get(&place).copied().unwrap_or(0) == 1;
    let id = |one: &Differs| format!("{key}-{}", one.path);
    let on = |one: &Differs| !one.clash ^ app.checked.contains(&id(one));
    let picked: Vec<String> = files.iter().filter(|one| on(one)).map(|one| one.path.clone()).collect();
    let most = if open { LISTED } else { SHOWN };
    let card = Card { app, pal, kit, name, width };
    let mut list = col().w_full().children(files.iter().take(most).map(|one| card.file(one, &id(one), on(one))));
    let more = files.len().saturating_sub(SHOWN);
    if more > 0 {
        let words = if open { "Show fewer".to_string() } else { format!("Show {more} more") };
        list = list.child(act(fold(pal, format!("{key}-more"), words, open), GenUiAction::SelectTab(place, usize::from(!open))));
    }
    if open && files.len() > LISTED {
        list = list.child(label(format!("and {} more", files.len() - LISTED), 13.0, pal.muted));
    }
    let word = match picked.len() {
        0 => "Choose what to keep".to_string(),
        1 => "Keep 1 file".into(),
        some => format!("Keep {some} files"),
    };
    let mut keep = button(pal, format!("{key}-keep"), word, if picked.is_empty() { Kind::Secondary } else { Kind::Primary }).grow(1.0);
    if !picked.is_empty() {
        keep = act(keep, GenUiAction::KeepTrial { name: name.into(), picked });
    }
    let clear = act(button(pal, format!("{key}-clear"), "Throw away", Kind::Ghost).shrink(), GenUiAction::ClearTrial { name: name.into(), from: from.into() });
    col()
        .w_full()
        .gap(8.0)
        .child(head(pal, title, "Your real files are as they were".into()))
        .child(list)
        .child(row().w_full().pt(4.0).gap(8.0).center_y().child(keep).child(clear))
}
