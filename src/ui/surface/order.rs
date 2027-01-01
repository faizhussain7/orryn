use super::{GAP, Scene};
use crate::surface::{Kind, Node, number};
use crate::ui::surface::letters;

const WIDE: f32 = 620.0;
const BLOCK: f32 = 110.0;
const NOTE: f32 = 190.0;
pub(super) const BETWEEN: f32 = 32.0;

pub(super) fn quiz(node: &Node) -> bool {
    node.kind == Kind::Choose && node.right.is_some() && node.when.is_none()
}

fn control(node: &Node) -> bool {
    matches!(node.kind, Kind::Slider | Kind::Toggle | Kind::Input) || node.kind == Kind::Choose && node.right.is_none()
}

fn shows(node: &Node) -> bool {
    matches!(node.kind, Kind::Table | Kind::Chart | Kind::Line | Kind::Share | Kind::Stat | Kind::Ring | Kind::Progress)
        || matches!(node.kind, Kind::Row | Kind::Grid) && node.children.iter().any(shows)
}

fn worked_out(node: &Node, counts: &impl Fn(&Node) -> bool) -> bool {
    match node.kind {
        Kind::Progress | Kind::Ring => node.arg(1).contains('{'),
        Kind::Stat => node.arg(1).contains('{') && counts(node),
        Kind::Row | Kind::Grid => !node.children.is_empty() && node.children.iter().all(|child| worked_out(child, counts)),
        _ => false,
    }
}

pub(super) fn order(nodes: &[Node], counts: &impl Fn(&Node) -> bool) -> Vec<usize> {
    let mut all: Vec<usize> = (0..nodes.len()).collect();
    let advice = |node: &Node| node.kind == Kind::Callout;
    if let Some(first) = nodes.iter().position(control) {
        let (up, down): (Vec<usize>, Vec<usize>) =
            all[first..].iter().partition(|at| worked_out(&nodes[**at], counts) || advice(&nodes[**at]) && nodes[first..].iter().any(|node| worked_out(node, counts)));
        all.truncate(first);
        all.extend(up);
        all.extend(down);
        return all;
    }
    let lone = nodes.iter().filter(|node| advice(node)).count() == 1;
    if let Some(at) = nodes.iter().position(|node| advice(node) && node.when.is_none())
        && lone
        && nodes[..at].iter().any(shows)
    {
        all.remove(at);
        all.insert(usize::from(nodes.first().is_some_and(|node| matches!(node.kind, Kind::Text | Kind::Title))), at);
    }
    all
}

pub(super) fn aside(nodes: &[Node]) -> Option<usize> {
    let at = nodes.len().checked_sub(1)?;
    let last = &nodes[at];
    let short = letters(last.arg(0)) * 12.5 <= NOTE;
    (at > 0 && last.kind == Kind::Note && last.when.is_none() && short).then_some(at)
}

fn lines(text: &str, size: f32, width: f32) -> f32 {
    (letters(text) * size / width.max(1.0)).ceil().max(1.0) * size * 1.45
}

pub(super) fn tall(node: &Node, width: f32) -> f32 {
    let rows = node.lines.iter().filter(|line| !line.trim().is_empty()).count() as f32;
    let inside = |gap: f32| node.children.iter().map(|child| tall(child, width) + gap).sum::<f32>();
    match node.kind {
        Kind::Stat => 66.0,
        Kind::Table => 30.0 + rows * 40.0,
        Kind::Chart if rows > 2.0 && rows <= 10.0 => 190.0,
        Kind::Chart | Kind::Share => 30.0 + rows * 34.0,
        Kind::Line => 220.0,
        Kind::Facts | Kind::Plan => 24.0 + rows * 37.0,
        Kind::Step => 44.0,
        Kind::Check => 40.0,
        Kind::Picture | Kind::Timer => 280.0,
        Kind::Choose if node.right.is_some() => 34.0 + 56.0 * node.args.len().saturating_sub(1) as f32,
        Kind::Choose | Kind::Input => 74.0,
        Kind::Slider | Kind::File => 64.0,
        Kind::Toggle | Kind::Button | Kind::Section => 44.0,
        Kind::Progress | Kind::Rating => 36.0,
        Kind::Ring => 66.0,
        Kind::Callout => 24.0 + lines(node.arg(1), 14.5, width),
        Kind::Tabs => 60.0 + node.children.iter().map(|tab| tall(tab, width)).fold(0.0, f32::max),
        Kind::Row => node.children.iter().map(|child| tall(child, width / 2.0)).fold(0.0, f32::max),
        Kind::Grid => inside(GAP) / node.arg(0).parse::<f32>().unwrap_or(2.0).clamp(1.0, 4.0),
        Kind::Deck => 170.0,
        Kind::Card | Kind::Column | Kind::Tab | Kind::Each => inside(GAP),
        _ => lines(node.arg(0), 13.5, width),
    }
}

fn whole(node: &Node) -> bool {
    let columns = node.lines.first().map_or(0, |line| line.trim_matches('|').split('|').count());
    matches!(node.kind, Kind::Deck | Kind::Picture) || node.kind == Kind::Table && columns > 3
}

fn follows(node: &Node, before: &Node) -> bool {
    matches!(node.kind, Kind::Text | Kind::Note | Kind::Callout | Kind::Bullet)
        || before.kind == Kind::Title
        || node.kind == before.kind && matches!(node.kind, Kind::Step | Kind::Check | Kind::Timer | Kind::Progress | Kind::Button | Kind::Stat)
        || quiz(node) && quiz(before)
}

pub(super) fn sides(nodes: &[Node], order: &[usize], width: f32) -> Option<[Vec<usize>; 2]> {
    if width < WIDE || order.iter().any(|at| whole(&nodes[*at])) {
        return None;
    }
    let half = (width - BETWEEN) / 2.0;
    let mut groups: Vec<(Vec<usize>, f32)> = Vec::new();
    for (place, at) in order.iter().enumerate() {
        let size = tall(&nodes[*at], half) + GAP;
        match groups.last_mut() {
            Some((group, sum)) if follows(&nodes[*at], &nodes[order[place - 1]]) => {
                group.push(*at);
                *sum += size;
            }
            _ => groups.push((vec![*at], size)),
        }
    }
    if groups.iter().filter(|(_, size)| *size >= BLOCK).count() < 2 {
        return None;
    }
    let mut sides = [Vec::new(), Vec::new()];
    let mut heights = [0.0, 0.0];
    for (group, size) in groups {
        let side = usize::from(heights[1] + 1.0 < heights[0]);
        sides[side].extend(group);
        heights[side] += size;
    }
    Some(sides)
}

impl Scene<'_> {
    pub(super) fn order(&self, nodes: &[Node]) -> Vec<usize> {
        let counts = |node: &Node| {
            let shown = self.text(node.arg(1));
            number(&shown).is_some() || shown.trim().is_empty()
        };
        let mut all = order(nodes, &counts);
        while all.last().is_some_and(|at| nodes[*at].kind == Kind::Divider) {
            all.pop();
        }
        let asked: Vec<&Node> = nodes.iter().filter(|node| quiz(node)).collect();
        if asked.len() > 1 && asked.iter().any(|node| self.values.get(&node.id).is_none_or(String::is_empty)) {
            let last = nodes.iter().rposition(quiz).unwrap_or(0);
            all.retain(|at| *at <= last || matches!(nodes[*at].kind, Kind::Note | Kind::Text));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::parse;

    fn kinds(source: &str) -> Vec<String> {
        let nodes = parse(source);
        let inside = &nodes[0].children;
        order(inside, &|_| true).into_iter().map(|at| format!("{:?}", inside[at].kind)).collect()
    }

    #[test]
    fn what_the_numbers_say_stands_above_the_sliders() {
        let source = "card \"Rent\"\n  slider pay \"Pay\" 0 9000 4000\n  slider rent \"Rent\" 0 4000 1200\n  stat \"Left\" \"{pay - rent}\"\n  progress \"Share\" {rent / pay * 100}\n  callout \"Guide\" \"Under 30%\"\n  button \"Ask\"";
        assert_eq!(kinds(source), ["Stat", "Progress", "Callout", "Slider", "Slider", "Button"]);
    }

    #[test]
    fn advice_leads_a_comparison_and_keeps_its_place_in_a_list() {
        let table = "card \"Phones\"\n  table \"T\"\n    A | B\n    1 | 2\n  callout \"Pick\" \"The first\"";
        assert_eq!(kinds(table), ["Callout", "Table"]);
        let list = "card \"Fix a plug\"\n  step \"One\"\n  callout \"Careful\" \"Turn the power off\"\n  step \"Two\"";
        assert_eq!(kinds(list), ["Step", "Callout", "Step"]);
    }

    #[test]
    fn a_wide_card_uses_two_sides_and_a_phone_does_not() {
        let nodes = parse("card \"Year\"\n  chart \"Month\"\n    Jan: 1\n    Feb: 2\n    Mar: 3\n  text \"March was high\"\n  share \"Where\"\n    A: 1\n    B: 2\n    C: 3\n  facts \"F\"\n    A: 1\n    B: 2\n    C: 3");
        let inside = &nodes[0].children;
        let all: Vec<usize> = (0..inside.len()).collect();
        assert!(sides(inside, &all, 360.0).is_none());
        assert_eq!(sides(inside, &all, 700.0), Some([vec![0, 1], vec![2, 3]]));
        assert!(sides(&inside[..2], &all[..2], 700.0).is_none());
    }
}
