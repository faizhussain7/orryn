use rune::{El, col, el, icon, row};

use super::super::icons;
use super::super::motion::MOVE;
use super::super::theme::{divider, label, strong};
use super::blocks::act;
use super::{GAP, Scene};
use crate::genui::GenUiAction;
use crate::surface::{Node, number};

const NAMES: f32 = 0.27;
const BETWEEN: f32 = 16.0;

fn plain(cell: &str) -> String {
    cell.trim_end_matches('*').trim_end().to_string()
}

fn empty(cell: &str) -> bool {
    matches!(cell.trim(), "" | "—" | "-" | "–")
}

fn measured(cells: &[String]) -> Option<(Vec<f64>, String)> {
    let all: Option<Vec<(f64, String)>> = cells.iter().map(|cell| number(&plain(cell))).collect();
    let all = all?;
    let unit = all.first()?.1.clone();
    all.iter().all(|(value, other)| *other == unit && *value >= 0.0).then(|| (all.iter().map(|(value, _)| *value).collect(), unit))
}

pub(super) fn versus(head: &[String], rows: &[Vec<String>]) -> bool {
    if !(3..=4).contains(&head.len()) || rows.iter().any(|row| row.len() != head.len()) {
        return false;
    }
    let starred = rows.iter().any(|row| row[1..].iter().filter(|cell| cell.ends_with('*')).count() == 1);
    let units: Vec<String> = rows.iter().filter_map(|row| measured(&row[1..]).map(|(_, unit)| unit)).collect();
    let mixed = units.iter().any(|unit| *unit != units[0]) || !units.is_empty() && units.len() < rows.len();
    starred || rows.len() > 1 && mixed
}

fn alike(row: &[String]) -> bool {
    row[1..].iter().all(|cell| plain(cell).eq_ignore_ascii_case(&plain(&row[1])) && !empty(cell))
}

impl Scene<'_> {
    pub(super) fn table(&self, node: &Node, key: &str, width: f32) -> El {
        let mut rows: Vec<Vec<String>> = node
            .lines
            .iter()
            .map(|line| line.trim_matches('|').split('|').map(|cell| self.text(cell.trim())).collect())
            .filter(|cells: &Vec<String>| cells.iter().any(|c| c.chars().any(char::is_alphanumeric)))
            .collect();
        if rows.is_empty() {
            return el().key(key);
        }
        let inside = self.inner(key, width);
        let head = rows.remove(0);
        let body = if versus(&head, &rows) { self.against(&head, &rows, key, inside) } else { self.sheet(&head, &rows, key, inside) };
        let table = col().key(key).w_full().gap(8.0).child(self.named(node, &head, &rows, key)).child(body);
        self.framed(key, table)
    }

    fn named(&self, node: &Node, head: &[String], rows: &[Vec<String>], key: &str) -> El {
        let pal = self.pal;
        let copy: Vec<String> = std::iter::once(head).chain(rows.iter().map(Vec::as_slice)).map(|row| row.join(" | ")).collect();
        let button = row()
            .key(format!("{key}-copy"))
            .role("button")
            .label("Copy table")
            .help("Copy table")
            .focusable(true)
            .size(32.0, 32.0)
            .radius(10.0)
            .center()
            .shrink()
            .hover(pal.raised)
            .press_scale(0.92)
            .child(icon(&icons::COPY, 15.0).color(pal.muted));
        row()
            .w_full()
            .gap(GAP)
            .center_y()
            .child(self.heading(&self.text(node.arg(0))).grow(1.0).min_w(0.0))
            .child(act(button, GenUiAction::CopyText(copy.join("\n"))))
    }

    fn against(&self, head: &[String], rows: &[Vec<String>], key: &str, width: f32) -> El {
        let pal = self.pal;
        let count = head.len() - 1;
        let first = (width * NAMES).floor();
        let each = ((width - first - BETWEEN * count as f32) / count as f32).floor();
        let mut top = row().w_full().gap(BETWEEN).child(el().w(first).shrink());
        for name in &head[1..] {
            top = top.child(label(name.clone(), 13.0, pal.muted).w(each).shrink().wrap_anywhere());
        }
        let mut list = col().w_full().gap(14.0).child(top);
        for cells in rows.iter().filter(|row| !alike(row)) {
            let values = measured(&cells[1..]).map(|(values, _)| values);
            let most = values.iter().flatten().copied().fold(0.0, f64::max);
            let starred = cells[1..].iter().any(|cell| cell.ends_with('*'));
            let mut line = row().key(format!("{key}-row-{}", cells[0])).w_full().gap(BETWEEN).items_start();
            line = line.child(label(cells[0].clone(), 14.0, pal.secondary).w(first).shrink().wrap_anywhere());
            for (at, cell) in cells[1..].iter().enumerate() {
                let best = cell.ends_with('*');
                let text = plain(cell);
                let words = if best || !starred { strong(text, 14.0, pal.text) } else { label(text, 14.0, pal.secondary) };
                let mut one = col().w(each).shrink().gap(6.0).child(words.w_full().wrap_anywhere());
                if let Some(value) = values.as_ref().and_then(|values| values.get(at)).filter(|_| most > 0.0) {
                    let color = if best { pal.accent } else { pal.border_strong };
                    one = one.child(self.track(&format!("{key}-{}-{at}", cells[0]), (value / most * 100.0) as f32, each, 6.0, color));
                }
                line = line.child(one);
            }
            list = list.child(line);
        }
        let same: Vec<String> = rows.iter().filter(|row| alike(row)).map(|row| format!("{} {}", plain(&row[1]), row[0].to_lowercase())).collect();
        if !same.is_empty() {
            let lead = if count == 2 { "Same on both" } else { "Same on all" };
            list = list.child(label(format!("{lead}: {}", same.join(", ")), 13.0, pal.muted).w_full().wrap_anywhere());
        }
        list
    }

    fn sheet(&self, head: &[String], rows: &[Vec<String>], key: &str, width: f32) -> El {
        let pal = self.pal;
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(head.len()).max(1);
        let numeric: Vec<bool> = (0..columns)
            .map(|at| at > 0 && !rows.is_empty() && rows.iter().all(|row| row.get(at).is_none_or(|cell| number(&plain(cell)).is_some() || empty(cell))))
            .collect();
        let cell_w = ((width - 12.0 * (columns - 1) as f32) / columns as f32).floor().max(84.0);
        let sort = format!("{key}-sort");
        let picked = self.app.picks.get(&sort).copied().unwrap_or(0);
        let mut shown: Vec<&Vec<String>> = rows.iter().collect();
        if picked > 0 {
            let of = |row: &Vec<String>| row.get((picked - 1) / 2).map(|cell| plain(cell)).unwrap_or_default();
            shown.sort_by(|a, b| {
                let (a, b) = (of(a), of(b));
                match (number(&a), number(&b)) {
                    (Some((x, _)), Some((y, _))) => x.total_cmp(&y),
                    _ => a.to_lowercase().cmp(&b.to_lowercase()),
                }
            });
            if picked % 2 == 0 {
                shown.reverse();
            }
        }
        let place = |cell: El, at: usize| {
            let holder = row().w(cell_w).shrink();
            if numeric[at] { holder.justify_end() } else { holder }.child(cell.max_w(cell_w))
        };
        let mut top = row().gap(12.0).pb(8.0);
        for at in 0..columns {
            let name = head.get(at).cloned().unwrap_or_default();
            let up = at * 2 + 1;
            let (mark, next) = match picked {
                now if now == up => (" ↑", up + 1),
                now if now == up + 1 => (" ↓", 0),
                _ => ("", up),
            };
            let color = if mark.is_empty() { pal.muted } else { pal.text };
            let cell = place(label(format!("{name}{mark}"), 13.0, color).wrap_anywhere(), at)
                .key(format!("{key}-head{at}"))
                .role("button")
                .label(format!("Sort by {name}"))
                .focusable(true);
            top = top.child(act(cell, GenUiAction::SelectTab(sort.clone(), next)));
        }
        let mut body = col().child(top);
        for cells in shown {
            let mut line = row().gap(12.0).py(10.0).items_start();
            for at in 0..columns {
                let cell = cells.get(at).map_or("", String::as_str);
                let text = plain(cell);
                let words = if cell.ends_with('*') {
                    strong(text, 14.0, pal.accent)
                } else {
                    label(text, 14.0, if at == 0 { pal.secondary } else { pal.text })
                };
                line = line.child(place(words.wrap_anywhere(), at));
            }
            let name = cells.first().cloned().unwrap_or_default();
            body = body.child(divider(pal)).child(line.key(format!("{key}-row-{name}")).motion(MOVE));
        }
        row().key(format!("{key}-grid")).w_full().scroll_x().child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(rows: &[&str]) -> Vec<Vec<String>> {
        rows.iter().map(|row| row.split('|').map(|cell| cell.trim().to_string()).collect()).collect()
    }

    #[test]
    fn a_comparison_is_told_from_a_list_of_numbers() {
        let phones = cells(&["Battery | 4700 mAh* | 3561 mAh", "Screen | 6.3 in* | 6.1 in", "Storage | 128 GB | 128 GB"]);
        let head = cells(&["Spec | Pixel 9 | iPhone 16"]).remove(0);
        assert!(versus(&head, &phones));
        assert!(alike(&phones[2]) && !alike(&phones[0]));
        let months = cells(&["Jan | 1200 | 2000", "Feb | 950 | 2000"]);
        assert!(!versus(&head, &months));
        assert!(!versus(&head, &cells(&["Lisbon | Portugal | Euro"])));
        assert!(!versus(&cells(&["A | B"]).remove(0), &cells(&["1 | 2*"])));
    }

    #[test]
    fn a_row_is_measured_only_when_every_cell_has_the_same_unit() {
        let of = |row: &str| measured(&cells(&[row])[0]);
        assert_eq!(of("4 kg | 2 kg").map(|(values, _)| values), Some(vec![4.0, 2.0]));
        assert!(of("4 kg | 2 in").is_none());
        assert!(of("4 kg | yes").is_none());
    }
}
