use std::collections::HashMap;

use parking_lot::Mutex;

use super::parts::Found;
use crate::screen::Item;

const BOOKS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Mark {
    pub part: u64,
    pub doc: String,
    pub id: usize,
}

#[derive(Default)]
struct Book {
    doc: String,
    marks: Vec<(Mark, String)>,
    numbers: HashMap<(String, usize), usize>,
}

static ALL: Mutex<Vec<Book>> = Mutex::new(Vec::new());

fn text(item: &Item) -> String {
    format!("{}\n{}\n{}\n{}", item.kind, item.label, item.tag, item.site)
}

impl Book {
    fn number(&mut self, found: &mut [Found], gone: &[(String, usize)]) {
        let mut free: Vec<usize> = gone.iter().filter_map(|key| self.numbers.remove(key)).collect();
        free.sort_unstable();
        for Found { item, part, doc } in found.iter_mut().filter(|one| one.item.no > 0) {
            let mark = Mark { part: *part, doc: doc.clone(), id: item.no };
            let key = (mark.doc.clone(), mark.id);
            let known = self.numbers.get(&key).copied().or_else(|| {
                let text = text(item);
                let at = free.iter().position(|number| self.marks[number - 1].1 == text)?;
                Some(free.remove(at))
            });
            let number = known.unwrap_or(self.marks.len() + 1);
            let entry = (mark, text(item));
            match self.marks.get_mut(number - 1) {
                Some(old) => *old = entry,
                None => self.marks.push(entry),
            }
            self.numbers.insert(key, number);
            item.no = number;
        }
    }
}

pub fn number(page: &str, found: &mut [Found], gone: &[(String, usize)]) {
    let mut all = ALL.lock();
    let mut book = match all.iter().position(|book| book.doc == page) {
        Some(at) => all.remove(at),
        None => Book { doc: page.to_string(), ..Book::default() },
    };
    book.number(found, gone);
    all.push(book);
    let extra = all.len().saturating_sub(BOOKS);
    all.drain(..extra);
}

pub fn add(found: &mut [Found]) {
    if let Some(book) = ALL.lock().last_mut() {
        book.number(found, &[]);
    }
}

pub fn find(number: usize) -> Result<Mark, String> {
    let all = ALL.lock();
    all.last()
        .and_then(|book| book.marks.get(number.checked_sub(1)?))
        .map(|(mark, _)| mark.clone())
        .ok_or_else(|| "There is no item with that number on the page".into())
}

#[cfg(test)]
mod tests {
    use super::{Book, Found};

    fn button(id: usize, label: &str) -> Found {
        let item = serde_json::from_value(serde_json::json!({
            "kind": "button", "label": label, "value": "", "tap": true, "edit": false, "tag": "", "no": id,
        }))
        .unwrap();
        Found { item, part: 0, doc: "a".into() }
    }

    fn numbers(found: &[Found]) -> Vec<usize> {
        found.iter().map(|one| one.item.no).collect()
    }

    #[test]
    fn an_item_keeps_its_number_while_the_page_changes() {
        let mut book = Book::default();
        let mut first = [button(1, "Home"), button(2, "Buy"), button(3, "Help")];
        book.number(&mut first, &[]);
        assert_eq!(numbers(&first), [1, 2, 3]);
        let mut banner = [button(9, "Accept"), button(1, "Home"), button(2, "Buy"), button(3, "Help")];
        book.number(&mut banner, &[]);
        assert_eq!(numbers(&banner), [4, 1, 2, 3], "a new banner does not move the others");
        let mut drawn_again = [button(1, "Home"), button(12, "Buy"), button(3, "Help")];
        book.number(&mut drawn_again, &[("a".into(), 2)]);
        assert_eq!(numbers(&drawn_again), [1, 2, 3], "the same button drawn again keeps its number");
        assert_eq!(book.marks[1].0.id, 12);
    }

    #[test]
    fn a_second_button_with_the_same_name_gets_its_own_number() {
        let mut book = Book::default();
        book.number(&mut [button(1, "Add to cart")], &[]);
        let mut lower = [button(2, "Add to cart")];
        book.number(&mut lower, &[]);
        assert_eq!(numbers(&lower), [2], "the first one is only scrolled away");
        assert_eq!(book.marks[0].0.id, 1);
    }
}
