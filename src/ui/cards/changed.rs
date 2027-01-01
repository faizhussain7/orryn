use rune::{El, col, icon, row};

use super::super::bits::{SPACE, TICK, fold};
use super::super::motion::{MOVE, arrive};
use super::super::theme::{Kind, Pal, label, marked, panel, strong};
use super::super::{App, icons};
use super::act;
use crate::chat::Message;
use crate::files::{Saved, What, comes_back, undone};
use crate::genui::{GenUiAction, UiBlock};

const SHOWN: usize = 4;
const LISTED: usize = 60;

#[derive(Clone, Debug, PartialEq)]
struct Line {
    path: String,
    what: What,
    from: Option<String>,
}

fn cut(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn lines(files: &[Saved]) -> Vec<Line> {
    let left: Vec<&str> = files.iter().filter_map(|one| one.from.as_deref()).collect();
    let mut all: Vec<Line> = Vec::new();
    for one in files {
        let what = one.what();
        if what == What::Removed && left.contains(&one.path.as_str()) {
            continue;
        }
        let Some(at) = all.iter().position(|known| known.path == one.path) else {
            all.push(Line { path: one.path.clone(), what, from: one.from.clone() });
            continue;
        };
        match (all[at].what, what) {
            (What::Made, What::Removed) => drop(all.remove(at)),
            (What::Removed, What::Made) => all[at].what = What::Changed,
            (What::Changed, What::Removed) => all[at].what = What::Removed,
            _ => {}
        }
    }
    let real = all.iter().any(|line| line.what != What::Folder);
    all.retain(|line| !real || line.what != What::Folder);
    all
}

fn headline(lines: &[Line]) -> String {
    let word = |line: &Line| match (line.what, &line.from) {
        (What::Made, Some(from)) if cut(from).0 == cut(&line.path).0 => "renamed",
        (What::Made, Some(_)) => "moved",
        (What::Made | What::Folder, _) => "made",
        (What::Changed, _) => "changed",
        (What::Removed, _) => "removed",
    };
    match lines {
        [] => "Nothing is different".into(),
        [only] => {
            let (word, name) = (word(only), cut(&only.path).1);
            let folder = if only.what == What::Folder { "the folder " } else { "" };
            format!("{}{} {folder}{name}", word[..1].to_uppercase(), &word[1..])
        }
        [first, ..] => {
            let kind = if first.what == What::Folder { "folders" } else { "files" };
            let same = lines.iter().all(|line| word(line) == word(first));
            format!("{} {kind} {}", lines.len(), if same { word(first) } else { "changed" })
        }
    }
}

pub fn title(files: &[Saved]) -> String {
    headline(&lines(files))
}

fn shared(lines: &[Line]) -> String {
    let mut folders = lines.iter().map(|line| cut(&line.path).0.split('/').collect::<Vec<_>>());
    let Some(first) = folders.next() else {
        return String::new();
    };
    let same = folders.fold(first, |same, next| same.into_iter().zip(next).take_while(|(a, b)| a == b).map(|(a, _)| a).collect());
    same.join("/")
}

fn about(line: &Line, place: &str) -> String {
    let (folder, _) = cut(&line.path);
    let inner = folder.strip_prefix(place).unwrap_or(folder).trim_start_matches('/');
    let word = match (line.what, line.from.as_deref().map(cut)) {
        (What::Made, Some((before, name))) if before == folder => format!("Renamed from {name}"),
        (What::Made, Some((before, _))) => format!("Moved from {}", if before.is_empty() { "your home folder" } else { before }),
        (What::Made, None) => "New".into(),
        (What::Changed, _) => "Changed".into(),
        (What::Removed, _) => "Removed".into(),
        (What::Folder, _) => "New folder".into(),
    };
    if inner.is_empty() { word } else { format!("{word}, in {inner}") }
}

fn file(pal: &Pal, line: &Line, place: &str, faded: bool, key: String) -> El {
    let glyph = if line.what == What::Folder { &icons::FOLDER } else { &icons::FILE };
    let (_, name) = cut(&line.path);
    let words = label(name, 14.5, pal.text).w_full().wrap_anywhere();
    row()
        .key(key)
        .w_full()
        .min_h(46.0)
        .py(4.0)
        .gap(SPACE)
        .center_y()
        .opacity(if faded { 0.45 } else { 1.0 })
        .child(row().w(TICK).shrink().center().child(icon(glyph, 17.0).color(pal.muted)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(words)
                .child(label(about(line, place), 13.0, pal.muted).w_full().wrap_anywhere()),
        )
}

pub fn view(app: &App, pal: &Pal, files: &[Saved], left: usize, key: &str) -> El {
    let (back, lines) = (undone(files), lines(files));
    let place = shared(&lines);
    let open = format!("{key}-all");
    let wide = app.picks.get(&open).copied().unwrap_or(0) == 1;
    let words = if back { "Everything is back where it was".to_string() } else { headline(&lines) };
    let mut told = col().grow(1.0).min_w(0.0).gap(2.0).child(strong(words, 16.0, pal.text).w_full().wrap_anywhere().role("status"));
    if !place.is_empty() {
        told = told.child(label(place.clone(), 13.0, pal.muted).w_full().wrap_anywhere());
    }
    let turn = match back {
        false => Some(("Undo", &icons::HISTORY, GenUiAction::Undo(files.to_vec()))),
        true if comes_back(files) => Some(("Redo", &icons::RETRY, GenUiAction::Redo(files.to_vec()))),
        true => None,
    };
    let turn = turn.map(|(name, glyph, action)| act(marked(pal, format!("{key}-undo"), glyph, name, Kind::Secondary).shrink(), action));
    let most = if wide { LISTED } else { SHOWN };
    let mut card = panel(pal)
        .key(key)
        .shrink()
        .gap(6.0)
        .motion(MOVE)
        .child(row().w_full().gap(SPACE).center_y().child(told).children(turn));
    let list = lines.iter().take(most).enumerate().map(|(at, line)| file(pal, line, &place, back, format!("{key}-file{at}")));
    if lines.len() > 1 || lines.first().is_some_and(|line| line.from.is_some()) {
        card = card.child(col().w_full().children(list));
    }
    let more = lines.len().saturating_sub(SHOWN);
    if more > 0 {
        let name = if wide { "Show fewer".to_string() } else { format!("Show {more} more") };
        card = card.child(act(fold(pal, format!("{key}-more"), name, wide), GenUiAction::SelectTab(open, usize::from(!wide))));
    }
    if left > 0 && !back {
        let word = if left == 1 { "1 more file".to_string() } else { format!("{left} more files") };
        card = card.child(label(format!("Undo leaves {word} as it is now"), 13.0, pal.muted).w_full().wrap_anywhere());
    }
    card
}

pub fn all(app: &App, pal: &Pal, message: &Message, key: &str) -> Option<El> {
    let files: Vec<Saved> = message.blocks.iter().flat_map(UiBlock::undoes).collect();
    let left = message.blocks.iter().map(|block| if let UiBlock::Changed { left, .. } = block { *left } else { 0 }).sum();
    let settled = message.ask.is_none() && !message.streaming;
    (settled && !files.is_empty()).then(|| view(app, pal, &files, left, &format!("{key}-changed")).transition(arrive()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(path: &str, written: &str, before: Option<&str>, from: Option<&str>) -> Saved {
        Saved { path: path.into(), written: written.into(), before: before.map(str::to_string), from: from.map(str::to_string) }
    }

    #[test]
    fn a_card_says_what_happened_to_the_files() {
        let (folder, made) = (one("a/new", "", None, None), one("a/new/b.txt", "m", None, None));
        let (changed, gone) = (one("a/c.txt", "m", Some("x"), None), one("a/d.txt", "", Some("x"), None));
        let told = title;
        assert_eq!(told(std::slice::from_ref(&folder)), "Made the folder new");
        assert_eq!(told(&[folder.clone(), made.clone()]), "Made b.txt");
        assert_eq!(told(std::slice::from_ref(&gone)), "Removed d.txt");
        assert_eq!(told(&[folder, made.clone(), one("a/e.txt", "m", None, None)]), "2 files made");
        assert_eq!(told(&[made, changed, gone]), "3 files changed");
    }

    #[test]
    fn a_moved_file_is_one_line_and_says_where_it_was() {
        let files = [
            one("Trips/Rome/train.pdf", "t", None, Some("Downloads/train.pdf")),
            one("Downloads/train.pdf", "", Some("x"), None),
            one("Trips/Rome/list/Rome.md", "r", None, None),
            one("Trips/Rome/b.txt", "r", None, Some("Trips/Rome/a.txt")),
            one("Trips/Rome/a.txt", "", Some("y"), None),
        ];
        let lines = lines(&files);
        let place = shared(&lines);
        assert_eq!(place, "Trips/Rome");
        let told: Vec<String> = lines.iter().map(|line| about(line, &place)).collect();
        assert_eq!(told, ["Moved from Downloads", "New, in list", "Renamed from a.txt"]);
        assert_eq!(headline(&lines[..1]), "Moved train.pdf");
        assert_eq!(headline(&lines), "3 files changed");
    }

    #[test]
    fn a_file_written_twice_in_one_reply_is_one_line() {
        let twice = [one("a.txt", "1", None, None), one("a.txt", "2", Some("x"), None)];
        assert_eq!(headline(&lines(&twice)), "Made a.txt");
        let gone = [one("a.txt", "1", None, None), one("a.txt", "", Some("x"), None)];
        assert!(lines(&gone).is_empty());
    }
}
