use crate::documents::relevant;

fn filler(n: usize) -> String {
    (0..n).map(|at| format!("Paragraph {at} talks about nothing in particular. ").repeat(6) + "\n").collect()
}

#[test]
fn a_short_file_is_given_whole() {
    let (text, partial) = relevant("one short note", "what does it say");
    assert_eq!(text, "one short note");
    assert!(!partial);
}

#[test]
fn a_long_file_keeps_its_start_and_the_part_asked_about() {
    let mut text = String::from("# Report\nIntro paragraph that opens the report.\n");
    text.push_str(&filler(150));
    text.push_str("\n## Warranty\nThe warranty lasts nineteen months from delivery.\n");
    text.push_str(&filler(150));
    let (picked, partial) = relevant(&text, "how long does the warranty last");
    assert!(partial);
    assert!(picked.contains("Intro paragraph"));
    assert!(picked.contains("nineteen months"), "the asked-about part was dropped");
    assert!(picked.len() < text.len());
}

#[test]
fn a_table_row_is_found_by_its_name() {
    let mut text = filler(150);
    text.push_str("\n| Item | Price |\n| --- | --- |\n| Widget | 12.50 |\n| Gadget | 99.00 |\n");
    text.push_str(&filler(150));
    let (picked, _) = relevant(&text, "price of the gadget");
    assert!(picked.contains("| Gadget | 99.00 |"), "{picked}");
}

#[test]
fn nothing_in_common_still_gives_a_spread_of_the_file() {
    let text = filler(300);
    let (picked, partial) = relevant(&text, "zebra quantum");
    assert!(partial && !picked.is_empty());
    assert!(picked.contains("Paragraph 0 "));
}

#[test]
fn a_part_that_is_close_in_meaning_is_read_even_when_no_word_matches() {
    let filler = "Rows of ordinary notes about the garden and the weather, written down each day.\n".repeat(900);
    let half = filler.len() / 2;
    let start = filler[..half].rfind('\n').unwrap() + 1;
    let text = format!("{}The holiday flat costs 900 a week.\n{}", &filler[..start], &filler[start..]);
    let close = |passages: &[String]| {
        Some(passages.iter().map(|one| if one.contains("holiday flat") { 0.9 } else { 0.1 }).collect())
    };
    let (picked, partial) = crate::documents::relevant_by(&text, "accommodation price", close);
    assert!(partial && picked.contains("holiday flat costs 900"));
}
