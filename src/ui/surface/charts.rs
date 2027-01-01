use rune::{El, col, el, row};
use rune_kit::LineChart;

use super::super::bits::{Level, levels};
use super::super::motion::MOVE;
use super::super::theme::label;
use super::super::{App, cards};
use super::blocks::{act, joined, tidy};
use super::{GAP, Scene};
use crate::genui::GenUiAction;
use crate::surface::{Kind, Node, grouped, number, series};

const SHORT_NAME: usize = 6;
const MOST_COLUMNS: usize = 10;
const TALL: f32 = 116.0;

impl Scene<'_> {
    fn hover(&self, key: &str) -> Option<usize> {
        self.app.picks.get(&format!("{key}-at")).copied()
    }

    pub(super) fn chart(&self, node: &Node, key: &str, width: f32) -> El {
        let title = self.text(node.arg(0));
        if node.kind == Kind::Line
            && let Some(lines) = self.lines(node, key, &title)
        {
            return self.framed(key, lines);
        }
        let mut unit = self.text(&node.unit);
        let points: Vec<(String, f32)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, value) =
                    line.rsplit_once('=').or_else(|| line.rsplit_once(':')).or_else(|| line.rsplit_once(' '))?;
                let value = self.text(value.trim().trim_matches('"'));
                let sign = value.trim().chars().next().filter(|c| "$€£₹¥".contains(*c));
                let (value, found) = number(&value)?;
                if unit.is_empty() {
                    unit = sign.map_or(found, String::from);
                }
                Some((self.text(name.trim().trim_matches('"')), value as f32))
            })
            .collect();
        let mut card = col().key(key).w_full().gap(10.0).shrink();
        if points.is_empty() {
            return card.child(self.heading(&title));
        }
        if node.kind == Kind::Line && points.len() > 1 {
            let (names, values): (Vec<String>, Vec<f32>) = points.into_iter().unzip();
            return self.framed(key, card.child(self.heading(&title)).child(self.line(key, &title, names, vec![(title.clone(), values)], unit)));
        }
        if points.iter().any(|(_, value)| *value < 0.0) {
            card = card.child(self.heading(&title));
            return self.framed(key, card.child(cards::chart(self.kit, key, &title, &unit, points.into_iter())));
        }
        let width = self.inner(key, width);
        let columns = points.len() > 2
            && points.len() <= MOST_COLUMNS
            && points.iter().all(|(name, _)| name.chars().count() <= SHORT_NAME);
        card = if columns {
            self.columns(card, key, &title, &unit, &points)
        } else {
            self.bars(card.child(self.heading(&title)), key, &unit, &points, width)
        };
        self.framed(key, card)
    }

    fn columns(&self, card: El, key: &str, title: &str, unit: &str, points: &[(String, f32)]) -> El {
        let most = points.iter().map(|(_, value)| *value).fold(f32::EPSILON, f32::max);
        let top = points.iter().position(|(_, value)| *value == most).unwrap_or(0);
        let at = self.hover(key).filter(|at| *at < points.len()).unwrap_or(top);
        let (name, value) = &points[at];
        let columns: Vec<Column> = points.iter().map(|(name, value)| Column { name, said: joined(&tidy(*value), unit), whole: None, part: value / most }).collect();
        let head = self.head(key, title, name, joined(&tidy(*value), unit), None);
        card.child(head).child(self.standing(key, &columns, at))
    }

    fn head(&self, key: &str, title: &str, name: &str, value: String, under: Option<String>) -> El {
        let pal = self.pal;
        let top = row().w_full().gap(GAP).center_y().child(self.heading(title).grow(1.0).min_w(0.0)).child(label(name, 13.0, pal.muted).shrink());
        col()
            .w_full()
            .gap(2.0)
            .child(top)
            .child(self.figure(key, value, 27.0, pal.text))
            .children(under.map(|under| label(under, 13.0, pal.muted).w_full().wrap_anywhere()))
    }

    fn standing(&self, key: &str, columns: &[Column], at: usize) -> El {
        let pal = self.pal;
        let bars = columns.iter().enumerate().map(|(index, column)| {
            let on = index == at;
            let fill = el()
                .key(format!("{key}-bar{index}"))
                .w_full()
                .h((TALL * column.part).max(4.0))
                .motion(MOVE)
                .radius(8.0)
                .fill(if on { pal.accent } else { pal.border_strong });
            let bar = match column.whole {
                Some(whole) => col().w_full().h((TALL * whole).max(4.0)).justify_end().radius(8.0).fill(pal.raised).child(fill),
                None => fill,
            };
            let one = col()
                .key(format!("{key}-col{index}"))
                .role("button")
                .label(format!("{}, {}", column.name, column.said))
                .a11y_selected(on)
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .h(TALL + 26.0)
                .justify_end()
                .items_center()
                .gap(8.0)
                .child(bar)
                .child(label(column.name, 12.5, if on { pal.text } else { pal.muted }).truncate());
            act(one, GenUiAction::SelectTab(format!("{key}-at"), index))
        });
        row().w_full().gap(if columns.len() > 7 { 6.0 } else { 10.0 }).items_end().children(bars)
    }

    fn bars(&self, card: El, key: &str, unit: &str, points: &[(String, f32)], width: f32) -> El {
        let most = points.iter().map(|(_, value)| *value).fold(f32::EPSILON, f32::max);
        let all: Vec<Level> = points
            .iter()
            .map(|(name, value)| Level { name: name.clone(), value: joined(&tidy(*value), unit), part: value / most, lead: (*value - most).abs() < f32::EPSILON })
            .collect();
        card.child(levels(self.pal, key, &all, width))
    }

    fn lines(&self, node: &Node, key: &str, title: &str) -> Option<El> {
        let rows: Vec<(String, Vec<f32>)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, cells) = line.split_once(':').or_else(|| line.split_once('='))?;
                let cells = self.text(cells);
                let values: Option<Vec<f32>> =
                    series(&cells).into_iter().map(|cell| number(cell).map(|(value, _)| value as f32)).collect();
                Some((self.text(name.trim().trim_matches('"')), values?))
            })
            .collect();
        let count = rows.iter().map(|(_, values)| values.len()).min()?;
        if count < 2 || rows.len() < 2 {
            return None;
        }
        let names: Vec<String> = rows.iter().map(|(name, _)| name.clone()).collect();
        let all: Vec<Series> = (0..count.min(5))
            .map(|at| {
                let name = match node.args.get(at + 1) {
                    Some(name) => self.text(name),
                    None => format!("Line {}", at + 1),
                };
                (name, rows.iter().map(|(_, values)| values[at]).collect())
            })
            .collect();
        let mut card = col().key(key).w_full().gap(10.0).shrink();
        if let Some([whole, part]) = within(&names, &all) {
            return Some(self.filled(card, key, title, &names, [whole, part], &self.text(&node.unit)));
        }
        if !title.is_empty() {
            card = card.child(self.heading(title));
        }
        Some(card.child(self.line(key, title, names, all, self.text(&node.unit))))
    }

    fn filled(&self, card: El, key: &str, title: &str, names: &[String], [whole, part]: [&Series; 2], unit: &str) -> El {
        let most = whole.1.iter().copied().fold(f32::EPSILON, f32::max);
        let at = self.hover(key).filter(|at| *at < names.len()).unwrap_or(names.len() - 1);
        let told = |at: usize| {
            let (all, some) = (whole.1[at], part.1[at]);
            (joined(&tidy(some), unit), format!("{}, from {} {}", part.0, joined(&tidy(all), unit), whole.0.to_lowercase()))
        };
        let columns: Vec<Column> = names
            .iter()
            .enumerate()
            .map(|(at, name)| {
                let (value, under) = told(at);
                Column { name, said: format!("{value} {under}"), whole: Some(whole.1[at] / most), part: part.1[at] / most }
            })
            .collect();
        let (value, under) = told(at);
        card.child(self.head(key, title, &names[at], value, Some(under))).child(self.standing(key, &columns, at))
    }

    fn line(&self, key: &str, title: &str, names: Vec<String>, all: Vec<Series>, unit: String) -> El {
        let place = format!("{key}-at");
        let mut chart = LineChart::new(format!("{key}-line"))
            .label(title)
            .labels(names)
            .height(168.0)
            .format(move |value| joined(&tidy(value), &unit))
            .hovered(self.hover(key))
            .on_hover(move |app: &mut App, at| match at {
                Some(at) => drop(app.picks.insert(place.clone(), at)),
                None => drop(app.picks.remove(&place)),
            });
        for (at, (name, values)) in all.into_iter().enumerate() {
            chart = chart.series_colored(name, values, self.shade(at));
        }
        chart.build(self.kit).w_full()
    }

    fn shade(&self, at: usize) -> rune::Color {
        let pal = self.pal;
        match at % 6 {
            0 => pal.accent,
            1 => pal.success,
            2 => pal.secondary,
            3 => pal.danger,
            4 => pal.accent.alpha(0.5),
            _ => pal.muted,
        }
    }

    pub(super) fn share(&self, node: &Node, key: &str, width: f32) -> El {
        let mut parts: Vec<(String, String, f32)> = node
            .lines
            .iter()
            .filter_map(|line| {
                let (name, value) = line.rsplit_once(':').or_else(|| line.rsplit_once('='))?;
                let shown = self.text(value.trim().trim_matches('"'));
                let (value, _) = number(&shown)?;
                (value > 0.0).then(|| (self.text(name.trim().trim_matches('"')), shown, value as f32))
            })
            .collect();
        parts.sort_by(|a, b| b.2.total_cmp(&a.2));
        let total: f32 = parts.iter().map(|(.., value)| value).sum();
        let mut card = col().key(key).w_full().gap(12.0).shrink();
        let title = self.text(node.arg(0));
        if !title.is_empty() {
            card = card.child(self.heading(&title));
        }
        if total <= 0.0 {
            return card;
        }
        let width = self.inner(key, width);
        let most = parts[0].2;
        let hundred = (total - 100.0).abs() <= 0.5;
        let all: Vec<Level> = parts
            .into_iter()
            .enumerate()
            .map(|(at, (name, shown, value))| {
                let percent = format!("{:.0}%", value / total * 100.0);
                let value_of = if shown.ends_with('%') || hundred { percent } else { format!("{}, {percent}", grouped(&shown)) };
                Level { name, value: value_of, part: value / most, lead: at == 0 }
            })
            .collect();
        self.framed(key, card.child(levels(self.pal, key, &all, width)))
    }
}

type Series = (String, Vec<f32>);

struct Column<'a> {
    name: &'a str,
    said: String,
    whole: Option<f32>,
    part: f32,
}

fn within<'a>(names: &[String], all: &'a [Series]) -> Option<[&'a Series; 2]> {
    let [first, second] = all else {
        return None;
    };
    let fits = |small: &Series, big: &Series| small.1.iter().zip(&big.1).all(|(small, big)| *small >= 0.0 && small <= big);
    let small = names.len() <= MOST_COLUMNS && names.iter().all(|name| name.chars().count() <= SHORT_NAME);
    match (small, fits(second, first), fits(first, second)) {
        (true, true, _) => Some([first, second]),
        (true, _, true) => Some([second, first]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_inside_another_is_drawn_as_filled_columns() {
        let names: Vec<String> = ["Jan", "Feb"].map(String::from).to_vec();
        let of = |name: &str, values: [f32; 2]| (name.to_string(), values.to_vec());
        let all = [of("Spending", [1200.0, 950.0]), of("Income", [2000.0, 2000.0])];
        assert_eq!(within(&names, &all).map(|[whole, part]| (whole.0.as_str(), part.0.as_str())), Some(("Income", "Spending")));
        assert!(within(&names, &[of("A", [1.0, 5.0]), of("B", [2.0, 3.0])]).is_none());
        assert!(within(&["A long name".into(), "Feb".into()], &all).is_none());
    }
}
