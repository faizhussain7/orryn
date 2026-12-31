use rune::{El, col, icon, row};

use super::super::theme::{Kind, Pal, button, label, strong};
use super::super::{App, icons};
use super::act;
use crate::files::{Saved, What, undone};
use crate::genui::GenUiAction;

const SHOWN: usize = 4;
const LISTED: usize = 60;

pub fn title(files: &[Saved]) -> String {
    let made: Vec<&Saved> = files.iter().filter(|one| one.what() != What::Folder).collect();
    let name = |path: &str| path.rsplit('/').next().unwrap_or(path).to_string();
    match made.as_slice() {
        [] => match files {
            [only] => format!("Made the folder {}", name(&only.path)),
            _ => format!("Made {} folders", files.len()),
        },
        [only] => {
            let word = match only.what() {
                What::Made => "Made",
                What::Removed => "Removed",
                What::Changed | What::Folder => "Changed",
            };
            format!("{word} {}", name(&only.path))
        }
        all => {
            let count = |what: What| all.iter().filter(|one| one.what() == what).count();
            let parts = [("made", What::Made), ("changed", What::Changed), ("removed", What::Removed)];
            let parts = parts.into_iter().map(|(word, what)| (word, count(what))).filter(|(_, count)| *count > 0);
            let told = parts.map(|(word, count)| format!("{count} {word}")).collect::<Vec<_>>().join(", ");
            format!("{} files: {told}", all.len())
        }
    }
}

fn file(pal: &Pal, one: &Saved) -> El {
    let (word, color) = match one.what() {
        What::Made => ("New", pal.success),
        What::Changed => ("Changed", pal.accent),
        What::Removed => ("Removed", pal.danger),
        What::Folder => ("Folder", pal.muted),
    };
    row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(label(word, 11.5, color).w(58.0).shrink())
        .child(label(one.path.clone(), 12.0, pal.secondary).grow(1.0).min_w(0.0).truncate())
}

pub fn view(app: &App, pal: &Pal, (command, files, left): (&str, &[Saved], usize), key: &str) -> El {
    let done = undone(files);
    let place = format!("{key}-all");
    let open = app.picks.get(&place).copied().unwrap_or(0) == 1;
    let mut head = row()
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
                .child(icon(&icons::FILE, 16.0).color(pal.accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(strong(title(files), 13.0, pal.text).w_full().truncate())
                .child(label(if done { "Undone" } else { command }, 11.5, pal.muted).w_full().truncate()),
        );
    if !done {
        let undo = button(pal, format!("{key}-undo"), "Undo", Kind::Secondary).shrink();
        head = head.child(act(undo, GenUiAction::Undo(files.to_vec())));
    }
    let most = if open { LISTED } else { SHOWN };
    let mut list = col().w_full().gap(7.0).pt(12.0).children(files.iter().take(most).map(|one| file(pal, one)));
    let more = files.len().saturating_sub(most);
    if open && more > 0 {
        list = list.child(label(format!("and {more} more"), 12.0, pal.muted));
    } else if open || more > 0 {
        let name = if open { "Show less".to_string() } else { format!("Show {more} more") };
        let turn = button(pal, format!("{key}-more"), name, Kind::Ghost).shrink();
        list = list.child(row().child(act(turn, GenUiAction::SelectTab(place, usize::from(!open)))));
    }
    if left > 0 && !done {
        let word = if left == 1 { "1 more file".to_string() } else { format!("{left} more files") };
        list = list.child(label(format!("Undo leaves {word} as it is now"), 11.5, pal.muted).w_full().wrap());
    }
    col().w_full().child(head).child(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_says_what_happened_to_the_files() {
        let one = |path: &str, written: &str, before: Option<&str>| Saved {
            path: path.into(),
            written: written.into(),
            before: before.map(str::to_string),
        };
        let (folder, made) = (one("a/new", "", None), one("a/new/b.txt", "m", None));
        let (changed, gone) = (one("a/c.txt", "m", Some("x")), one("a/d.txt", "", Some("x")));
        assert_eq!(title(std::slice::from_ref(&folder)), "Made the folder new");
        assert_eq!(title(&[folder.clone(), made.clone()]), "Made b.txt");
        assert_eq!(title(std::slice::from_ref(&gone)), "Removed d.txt");
        assert_eq!(title(&[folder, made.clone(), made, changed, gone]), "4 files: 2 made, 1 changed, 1 removed");
    }
}
