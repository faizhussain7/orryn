use super::{ID, PHONE, host_of};
use crate::documents;
use crate::screen::{Item, Screen};

const LINE: usize = 600;
const ROOM: usize = if PHONE { 2_400 } else { 7_000 };

fn pieces(line: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    for word in line.split_whitespace() {
        if found.last().is_some_and(|piece| !piece.is_empty() && piece.len() + word.len() > LINE) {
            found.push(String::new());
        }
        if let Some(piece) = found.last_mut() {
            if !piece.is_empty() {
                piece.push(' ');
            }
            piece.push_str(word);
        }
    }
    found
}

pub fn read(url: &str, find: &str) -> Result<Screen, String> {
    let (name, whole) = crate::reader::paper(url)?;
    let (text, short) = documents::relevant_within(&whole, find, ROOM, |passages| {
        crate::meaning::shared().closeness(find, passages, crate::meaning::PATIENCE)
    });
    let parts = crate::files::parts_in(&whole);
    let about = if short {
        format!("[This is a long PDF, so only the parts that fit best are here. To read all of it, call read_file with path {name} and part 1 to {parts}.]")
    } else {
        "[This is a PDF. All of its text is here.]".to_string()
    };
    let line = |label: String| Item { kind: "text".into(), label, ..Item::default() };
    let lines = text.lines().map(str::trim).filter(|text| !text.is_empty()).flat_map(pieces);
    let title = url.split(['?', '#']).next().and_then(|path| path.rsplit('/').next()).unwrap_or_default();
    Ok(Screen {
        id: ID.into(),
        name: host_of(url),
        title: crate::web::url_decode(title),
        url: url.to_string(),
        items: std::iter::once(about).chain(lines).map(line).collect(),
        ..Screen::default()
    })
}

#[cfg(test)]
mod tests {
    use super::{LINE, pieces};

    #[test]
    fn a_very_long_line_is_shown_whole_in_pieces() {
        let line = "word ".repeat(400);
        let found = pieces(line.trim());
        assert!(found.len() > 1 && found.iter().all(|piece| piece.len() <= LINE));
        assert_eq!(found.join(" "), line.trim());
    }
}
