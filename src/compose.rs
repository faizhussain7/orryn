use crate::genui::{ChartBar, ChecklistItem, SuggestionChip, TimelineStep, UiBlock};

#[allow(clippy::large_enum_variant)]
pub enum Segment {
    Text(String),
    Block(UiBlock),
}

struct Found {
    blocks: Vec<UiBlock>,
    used: usize,
}

pub fn compose(body: &str, scope: u64) -> Vec<Segment> {
    let lines: Vec<&str> = body.lines().collect();
    let mut segments = Vec::new();
    let mut prose: Vec<&str> = Vec::new();
    let mut fenced = false;
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            let id = format!("c{scope}-{}", segments.len());
            let rest = &lines[at..];
            let heading = prose
                .iter()
                .rposition(|l| !l.trim().is_empty())
                .and_then(|i| heading_of(prose[i]).map(|title| (i, title)));
            let title = heading.as_ref().map(|(_, title)| title.clone());
            let found = table(rest, title.clone())
                .or_else(|| checklist(rest, title.clone(), &id))
                .or_else(|| steps(rest, title.clone()))
                .or_else(|| pairs(rest, title));
            if let Some(found) = found {
                if let Some((index, _)) = heading {
                    prose.truncate(index);
                }
                flush(&mut segments, &mut prose);
                segments.extend(found.blocks.into_iter().map(Segment::Block));
                at += found.used;
                continue;
            }
        }
        prose.push(line);
        at += 1;
    }
    flush(&mut segments, &mut prose);
    segments
}

fn flush(segments: &mut Vec<Segment>, prose: &mut Vec<&str>) {
    let text = prose.join("\n");
    if !text.trim().is_empty() {
        segments.push(Segment::Text(text.trim_matches('\n').to_string()));
    }
    prose.clear();
}

fn plain(text: &str) -> String {
    text.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .trim()
        .to_string()
}

fn heading_of(line: &str) -> Option<String> {
    let line = line.trim();
    let title = if line.starts_with('#') {
        plain(line.trim_start_matches('#'))
    } else if line.ends_with(':') || (line.starts_with("**") && line.ends_with("**")) {
        plain(line).trim_end_matches(':').to_string()
    } else {
        return None;
    };
    (!title.is_empty() && title.chars().count() <= 60).then_some(title)
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(plain)
        .collect()
}

fn is_rule(line: &str) -> bool {
    let line = line.trim();
    line.contains('-') && line.contains('|') && line.chars().all(|c| "|-: ".contains(c))
}

fn table(lines: &[&str], title: Option<String>) -> Option<Found> {
    if !lines.first()?.contains('|') || !is_rule(lines.get(1)?) {
        return None;
    }
    let headers = cells(lines[0]);
    let rows: Vec<Vec<String>> = lines[2..]
        .iter()
        .take_while(|l| l.contains('|'))
        .map(|l| cells(l))
        .collect();
    if rows.is_empty() {
        return None;
    }
    let used = rows.len() + 2;
    let chart = chart_from(&headers, &rows);
    let mut blocks = vec![UiBlock::Table {
        title: title.unwrap_or_else(|| "Table".into()),
        headers,
        rows,
    }];
    blocks.extend(chart);
    Some(Found { blocks, used })
}

pub fn number(cell: &str) -> Option<(f64, String)> {
    let cell = cell
        .trim()
        .trim_start_matches(['$', '₹', '€', '£', '~', '≈']);
    let end = cell
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))
        .unwrap_or(cell.len());
    let value = cell[..end].replace(',', "").parse::<f64>().ok()?;
    let unit = cell[end..].trim();
    (unit.chars().count() <= 6 && !unit.chars().any(|c| c.is_ascii_digit()))
        .then(|| (value, unit.to_string()))
}

fn chart_from(headers: &[String], rows: &[Vec<String>]) -> Option<UiBlock> {
    if !(2..=12).contains(&rows.len()) {
        return None;
    }
    (1..headers.len()).find_map(|column| {
        let values: Vec<(f64, String)> = rows
            .iter()
            .map(|row| row.get(column).and_then(|cell| number(cell)))
            .collect::<Option<_>>()?;
        let unit = values[0].1.clone();
        if values.iter().any(|(_, other)| *other != unit) {
            return None;
        }
        Some(UiBlock::Chart {
            title: headers[column].clone(),
            unit,
            bars: rows
                .iter()
                .zip(values)
                .map(|(row, (value, _))| ChartBar {
                    label: row[0].clone(),
                    value,
                })
                .collect(),
        })
    })
}

fn bullet(line: &str) -> Option<&str> {
    let line = line.trim_start();
    line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
}

fn task(line: &str) -> Option<(bool, String)> {
    let rest = bullet(line)?;
    let (done, text) = if let Some(text) = rest.strip_prefix("[ ] ") {
        (false, text)
    } else {
        let text = rest
            .strip_prefix("[x] ")
            .or_else(|| rest.strip_prefix("[X] "))?;
        (true, text)
    };
    Some((done, plain(text)))
}

fn checklist(lines: &[&str], title: Option<String>, id: &str) -> Option<Found> {
    let items: Vec<ChecklistItem> = lines
        .iter()
        .map_while(|line| task(line))
        .enumerate()
        .map(|(i, (done, label))| ChecklistItem {
            id: format!("{id}-{i}"),
            label,
            done,
        })
        .collect();
    if items.len() < 2 {
        return None;
    }
    let used = items.len();
    Some(Found {
        blocks: vec![UiBlock::Checklist {
            title: title.unwrap_or_else(|| "To do".into()),
            items,
        }],
        used,
    })
}

fn numbered(line: &str) -> Option<&str> {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if !(1..=2).contains(&digits) {
        return None;
    }
    line[digits..]
        .strip_prefix(". ")
        .or_else(|| line[digits..].strip_prefix(") "))
}

fn split_title(text: &str) -> (String, String) {
    let text = plain(text);
    for mark in [": ", " — ", " – ", " - "] {
        if let Some((title, detail)) = text.split_once(mark)
            && title.chars().count() <= 60
        {
            return (title.to_string(), detail.to_string());
        }
    }
    (text.trim_end_matches(':').to_string(), String::new())
}

fn steps(lines: &[&str], title: Option<String>) -> Option<Found> {
    let mut steps: Vec<TimelineStep> = Vec::new();
    let mut used = 0;
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at];
        if let Some(text) = numbered(line) {
            let (title, detail) = split_title(text);
            steps.push(TimelineStep {
                title,
                detail,
                status: "pending".into(),
            });
        } else if line.starts_with([' ', '\t']) && !line.trim().is_empty() {
            let step = steps.last_mut()?;
            if line.contains("```") {
                return None;
            }
            let more = plain(bullet(line).unwrap_or(line));
            if !step.detail.is_empty() {
                step.detail.push(' ');
            }
            step.detail.push_str(&more);
        } else if line.trim().is_empty()
            && lines[at + 1..]
                .iter()
                .find(|l| !l.trim().is_empty())
                .is_some_and(|l| numbered(l).is_some())
        {
        } else {
            break;
        }
        at += 1;
        used = at;
    }
    if steps.len() < 3 {
        return None;
    }
    Some(Found {
        blocks: vec![UiBlock::Timeline {
            title: title.unwrap_or_else(|| "Steps".into()),
            steps,
        }],
        used,
    })
}

fn pair(line: &str) -> Option<(String, String)> {
    let (key, value) = plain(bullet(line)?)
        .split_once(": ")
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))?;
    let short = key.chars().count() <= 28 && key.split_whitespace().count() <= 4;
    (short && !value.is_empty() && value.chars().count() <= 120).then_some((key, value))
}

fn pairs(lines: &[&str], title: Option<String>) -> Option<Found> {
    let rows: Vec<(String, String)> = lines.iter().map_while(|line| pair(line)).collect();
    if rows.len() < 3 {
        return None;
    }
    let used = rows.len();
    Some(Found {
        blocks: vec![UiBlock::KeyValue {
            title: title.unwrap_or_else(|| "Details".into()),
            rows,
        }],
        used,
    })
}

pub fn follow_ups(body: &str, segments: &[Segment], scope: u64) -> Vec<SuggestionChip> {
    let mut picks: Vec<(String, String)> = Vec::new();
    for segment in segments {
        let Segment::Block(block) = segment else {
            continue;
        };
        match block {
            UiBlock::Table { .. } => picks.push((
                "Which should I pick?".into(),
                "Based on that comparison, which would you pick and why?".into(),
            )),
            UiBlock::Timeline { steps, .. } => {
                if let Some(first) = steps.first() {
                    picks.push((
                        "Detail the first step".into(),
                        format!("Break this step into smaller actions: {}", first.title),
                    ));
                }
            }
            UiBlock::Checklist { .. } => picks.push((
                "What comes first?".into(),
                "Which of those should I do first, and why?".into(),
            )),
            _ => {}
        }
    }
    if body.contains("```") {
        picks.push((
            "Explain the code".into(),
            "Explain that code step by step".into(),
        ));
    }
    picks.push(("Say it simply".into(), "Explain that more simply".into()));
    picks.push((
        "Give an example".into(),
        "Give me a concrete example of that".into(),
    ));
    picks.dedup_by(|a, b| a.0 == b.0);
    picks
        .into_iter()
        .take(3)
        .enumerate()
        .map(|(i, (label, prompt))| SuggestionChip {
            id: format!("next-{scope}-{i}"),
            label,
            prompt,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(body: &str) -> Vec<&'static str> {
        compose(body, 1)
            .iter()
            .map(|segment| match segment {
                Segment::Text(_) => "text",
                Segment::Block(UiBlock::Table { .. }) => "table",
                Segment::Block(UiBlock::Chart { .. }) => "chart",
                Segment::Block(UiBlock::Checklist { .. }) => "checklist",
                Segment::Block(UiBlock::Timeline { .. }) => "steps",
                Segment::Block(UiBlock::KeyValue { .. }) => "pairs",
                Segment::Block(_) => "other",
            })
            .collect()
    }

    #[test]
    fn plain_markdown_becomes_components() {
        let table = "Here:\n\n## Speed\n| Language | Time |\n|---|---|\n| Rust | 2 ms |\n| Python | 40 ms |";
        assert_eq!(kinds(table), ["text", "table", "chart"]);
        assert_eq!(kinds("- [ ] one\n- [x] two"), ["checklist"]);
        assert_eq!(kinds("1. Plan: a\n\n2. Build\n3. Ship"), ["steps"]);
        assert_eq!(
            kinds("- RAM: 12 GB\n- Disk: 65 GB\n- OS: Android"),
            ["pairs"]
        );
    }

    #[test]
    fn code_and_ordinary_prose_are_left_alone() {
        assert_eq!(kinds("```\n1. a\n2. b\n3. c\n```"), ["text"]);
        assert_eq!(kinds("Just a sentence.\n- one\n- two"), ["text"]);
    }
}
