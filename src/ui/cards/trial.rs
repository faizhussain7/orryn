use rune::{Color, El, col, icon, row};

use super::super::theme::{Kind, Pal, button, label, strong};
use super::super::{App, icons};
use super::act;
use crate::files::{Differs, What};
use crate::genui::GenUiAction;

const SHOWN: usize = 6;
const LISTED: usize = 200;

pub fn mark(pal: &Pal, on: bool) -> El {
    let box_of = row().size(18.0, 18.0).radius(5.0).center().shrink();
    if on {
        box_of.fill(pal.accent).child(icon(&icons::CHECK, 13.0).color(pal.accent_fg))
    } else {
        box_of.border(1.5, pal.border_strong).fill(Color::TRANSPARENT)
    }
}

pub fn head(pal: &Pal, glyph: &'static rune::Icon, title: String, note: String) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            row()
                .size(34.0, 34.0)
                .radius(11.0)
                .center()
                .shrink()
                .fill(pal.raised)
                .child(icon(glyph, 16.0).color(pal.accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong(title, 13.0, pal.text).w_full().truncate())
                .child(label(note, 11.5, pal.muted).w_full().truncate()),
        )
}

fn file(pal: &Pal, one: &Differs, id: String, on: bool) -> El {
    let (word, color) = match one.what {
        What::Made => ("New", pal.success),
        What::Changed => ("Changed", pal.accent),
        What::Removed => ("Removed", pal.danger),
        What::Folder => ("Folder", pal.muted),
    };
    let mut words = col().grow(1.0).min_w(0.0).gap(1.0).child(label(one.path.clone(), 12.0, pal.secondary).w_full().truncate());
    if one.clash {
        words = words.child(label("You changed the real one too. Keeping replaces it", 11.5, pal.danger).w_full().wrap());
    }
    let line = row()
        .key(id.clone())
        .role("checkbox")
        .label(format!("{word} {}", one.path))
        .checked(on)
        .focusable(true)
        .w_full()
        .min_h(30.0)
        .py(3.0)
        .gap(10.0)
        .center_y()
        .child(mark(pal, on))
        .child(label(word, 11.5, color).w(58.0).shrink())
        .child(words);
    act(line, GenUiAction::ToggleCheck(id))
}

fn count(files: usize) -> String {
    if files == 1 { "1 file differs".into() } else { format!("{files} files differ") }
}

pub fn view(app: &App, pal: &Pal, (name, from, files, over): (&str, &str, &[Differs], bool), key: &str) -> El {
    let folder = from.rsplit('/').next().unwrap_or(from);
    if over {
        return head(pal, &icons::BENCH, format!("Tried in a copy of {folder}"), "The copy was cleared. Your files stayed as they were".into());
    }
    let place = format!("{key}-all");
    let open = app.picks.get(&place).copied().unwrap_or(0) == 1;
    let id = |one: &Differs| format!("{key}-{}", one.path);
    let on = |one: &Differs| !one.clash ^ app.checked.contains(&id(one));
    let picked: Vec<String> = files.iter().filter(|one| on(one)).map(|one| one.path.clone()).collect();
    let most = if open { LISTED } else { SHOWN };
    let mut list = col().w_full().gap(2.0).pt(10.0).children(files.iter().take(most).map(|one| file(pal, one, id(one), on(one))));
    let more = files.len().saturating_sub(most);
    if open && more > 0 {
        list = list.child(label(format!("and {more} more"), 12.0, pal.muted));
    } else if open || more > 0 {
        let word = if open { "Show less".to_string() } else { format!("Show {more} more") };
        let turn = button(pal, format!("{key}-more"), word, Kind::Ghost).shrink();
        list = list.child(row().child(act(turn, GenUiAction::SelectTab(place, usize::from(!open)))));
    }
    let word = match picked.len() {
        0 => "Choose what to keep".to_string(),
        some if some == files.len() => "Keep".into(),
        1 => "Keep 1 file".into(),
        some => format!("Keep {some} files"),
    };
    let mut keep = button(pal, format!("{key}-keep"), word, if picked.is_empty() { Kind::Secondary } else { Kind::Primary }).shrink();
    if !picked.is_empty() {
        keep = act(keep, GenUiAction::KeepTrial { name: name.into(), picked });
    }
    let clear = act(button(pal, format!("{key}-clear"), "Clear", Kind::Ghost).shrink(), GenUiAction::ClearTrial { name: name.into(), from: from.into() });
    col()
        .w_full()
        .child(head(pal, &icons::BENCH, format!("Tried in a copy of {folder}"), format!("{}. Your files are as they were", count(files.len()))))
        .child(list)
        .child(row().w_full().pt(12.0).gap(8.0).flex_wrap().child(keep).child(clear))
}
