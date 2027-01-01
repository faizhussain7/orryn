use crate::surface::{Node, Part, parse, problems, split};

fn kinds(reply: &str) -> Vec<String> {
    let mut all = Vec::new();
    fn walk(nodes: &[Node], all: &mut Vec<String>) {
        for node in nodes {
            all.push(format!("{:?}", node.kind));
            walk(&node.children, all);
        }
    }
    for part in split(reply) {
        if let Part::Surface(nodes) = part {
            walk(&nodes, &mut all);
        }
    }
    all
}

fn args(reply: &str, kind: &str) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    fn walk(nodes: &[Node], kind: &str, all: &mut Vec<Vec<String>>) {
        for node in nodes {
            if format!("{:?}", node.kind) == kind {
                all.push(node.args.clone());
            }
            walk(&node.children, kind, all);
        }
    }
    for part in split(reply) {
        if let Part::Surface(nodes) = part {
            walk(&nodes, kind, &mut all);
        }
    }
    all
}

#[test]
fn the_ways_models_really_write_an_interface_all_read_the_same() {
    let double = "```ui\ncard \"Recipe\"\n  stat \"Time\" \"20 min\"\n  step \"Boil\" \"Boil water\"\n```";
    let single = "```ui\ncard 'Recipe'\n  stat 'Time' '20 min'\n  step 'Boil' 'Boil water'\n```";
    let bulleted = "```ui\n- card \"Recipe\"\n  - stat \"Time\" \"20 min\"\n  - step \"Boil\" \"Boil water\"\n```";
    let loud = "```UI\nCARD \"Recipe\"\n  STAT \"Time\" \"20 min\"\n  STEP \"Boil\" \"Boil water\"\n```";
    let unnamed = "```\ncard \"Recipe\"\n  stat \"Time\" \"20 min\"\n  step \"Boil\" \"Boil water\"\n```";
    let want = kinds(double);
    assert_eq!(want, ["Card", "Stat", "Step"]);
    for (name, reply) in [("single quotes", single), ("bullets", bulleted), ("capitals", loud), ("no name", unnamed)] {
        assert_eq!(kinds(reply), want, "{name}");
        assert_eq!(args(reply, "Stat"), [["Time", "20 min"]], "{name}");
    }
}

#[test]
fn an_unquoted_expression_stays_in_one_piece() {
    let reply = "```ui\ncard \"B\"\n  slider a \"A\" 0 10 5\n  progress \"Share\" {a / 10 * 100}\n  ring \"R\" {a * 10}\n```";
    assert_eq!(args(reply, "Progress"), [["Share", "{a / 10 * 100}"]]);
    assert_eq!(args(reply, "Ring"), [["R", "{a * 10}"]]);
    assert!(problems(reply).is_empty(), "{:?}", problems(reply));
}

#[test]
fn an_apostrophe_is_not_a_quote() {
    let reply = "```ui\ncard 'Sam\\'s plan'\n  text \"It's fine\"\n  text 'don't worry'\n```";
    let texts = args(reply, "Text");
    assert_eq!(texts[0], ["It's fine"]);
    assert_eq!(texts[1], ["don't worry"]);
}

#[test]
fn every_kind_of_element_can_be_written() {
    let reply = "```ui\ncard \"All\"\n  row\n    stat \"A\" \"1\"\n    progress \"P\" 50\n    ring \"R\" 70\n    rating \"S\" 4\n  grid\n    badge \"New\"\n    text \"Hello\"\n  section \"Part\"\n    note \"Small\"\n    title \"Big\"\n    divider\n  tabs\n    tab \"One\"\n      step \"S\" \"D\"\n      bullet \"B\"\n  callout \"C\" tone=warn\n  chart \"Bars\"\n    A: 1\n  line \"Trend\" \"X\"\n    Jan: 1\n  share \"Mix\"\n    A: 1\n  table \"T\"\n    H | I\n    1 | 2\n  facts \"F\"\n    K: V\n  plan 1\n    Do it\n  check \"Done\"\n  input who \"Name\"\n  slider n \"N\" 0 9 3\n  toggle on \"On\"\n  choose pick \"Pick\" \"a\" \"b\"\n  link \"Docs\" https://rust-lang.org\n  button \"Go\" > Go {who}\n  timer \"Tea\" 5m\n  countdown \"Trip\" 2030-01-31\n  deck\n    card \"One\"\n      text \"First\"\n  each x \"a; b\"\n    text \"{x}\"\n```";
    let found = kinds(reply);
    for kind in [
        "Card", "Row", "Stat", "Progress", "Ring", "Rating", "Grid", "Badge", "Text", "Section", "Note", "Title",
        "Divider", "Tabs", "Tab", "Step", "Bullet", "Callout", "Chart", "Line", "Share", "Table", "Facts", "Plan",
        "Check", "Input", "Slider", "Toggle", "Choose", "Link", "Button", "Each", "Timer", "Countdown", "Deck",
    ] {
        assert!(found.iter().any(|k| k == kind), "{kind} was not read");
    }
    assert!(problems(reply).is_empty(), "{:?}", problems(reply));
}

#[test]
fn what_is_wrong_in_an_interface_is_named_so_the_model_can_fix_it() {
    for (reply, word) in [
        ("```ui\ncard \"A\"\n  stat \"Users\"\n```", "no value"),
        ("```ui\ncard \"A\"\n  ring \"Done\" lots\n```", "number"),
        ("```ui\ncard \"A\"\n  stat \"X\" \"{missing * 2}\"\n```", "missing"),
        ("```ui\ncard \"A\"\n  slider d \"Days\" 1\n```", "minimum"),
        ("```ui\nchart \"C\"\n```", "no rows"),
        ("```ui\nchart \"C\"\n  Jan: lots\n```", "Name: number"),
        ("```ui\ncard \"A\"\n  input q \"Q\"\n  input q \"Again\"\n```", "both named"),
        ("```ui\neach p \"a; b\"\n```", "nothing indented"),
        ("```ui\ncard \"Q\"\n  choose a \"Pick\" \"X\" \"Y\" right=\"Z\"\n```", "not one of its options"),
        ("```ui\ncard \"T\"\n  timer \"Tea\" soon\n```", "Tea"),
        ("```ui\ncard \"T\"\n  countdown \"Trip\" someday\n```", "Trip"),
    ] {
        let found = problems(reply).join(" | ");
        assert!(found.contains(word), "{reply:?} gave {found:?}");
    }
}

#[test]
fn invented_links_and_half_written_lines_never_reach_the_screen() {
    let reply = "```ui\ncard \"A\"\n  link \"Docs\" https://example.com/docs\n  link \"Real\" https://rust-lang.org\n  but";
    assert_eq!(args(reply, "Link"), [["Real", "https://rust-lang.org"]]);
}

#[test]
fn a_huge_or_deep_interface_is_cut_not_crashed() {
    let wide: String = (0..400).map(|n| format!("text \"Line {n}\"\n")).collect();
    let nodes = parse(&wide);
    assert!(nodes.len() <= 200);
    let mut deep = String::new();
    for level in 0..30 {
        deep.push_str(&format!("{}card \"L{level}\"\n", "  ".repeat(level)));
    }
    deep.push_str(&format!("{}text \"bottom\"\n", "  ".repeat(30)));
    let _ = parse(&deep);
    assert!(!problems(&format!("```ui\n{deep}```")).is_empty());
}

#[test]
fn the_interface_guide_reaches_the_model_only_when_cards_are_on() {
    let mut on = super::Run::with(&["Fine."]);
    on.ask("Compare two phones for me");
    assert!(on.model.script.seen(0).context.contains("```ui"));

    let mut off = super::Run::with(&["Fine."]);
    off.state.write().settings.show_cards = false;
    off.ask("Compare two phones for me");
    assert!(!off.model.script.seen(0).context.contains("```ui"));
}

#[test]
fn a_broken_interface_is_sent_back_once_and_the_fixed_one_is_shown() {
    let broken = "Here you go.\n```ui\ncard \"Phones\"\n  stat \"Pixel\"\n  ring \"Battery\" lots\n```";
    let fixed = "Here you go.\n```ui\ncard \"Phones\"\n  stat \"Pixel\" \"$799\"\n  ring \"Battery\" 80\n```";
    let mut run = super::Run::with(&[broken, fixed]);
    let answer = run.ask("Compare two phones for me").to_string();
    assert_eq!(run.model.script.calls(), 2, "{answer}");
    let second = run.model.script.seen(1);
    assert!(second.last_user().contains("no value") && second.last_user().contains("number"), "{}", second.last_user());
    assert!(problems(&answer).is_empty(), "{answer}");
    assert!(answer.contains("$799"));
}

#[test]
fn an_interface_that_stays_broken_is_still_shown_after_one_try() {
    let broken = "```ui\ncard \"A\"\n  stat \"Users\"\n```";
    let mut run = super::Run::with(&[broken, broken, broken]);
    let answer = run.ask("Compare two phones for me").to_string();
    assert!(run.model.script.calls() <= 2, "it kept asking: {}", run.model.script.calls());
    assert!(!answer.trim().is_empty());
}

#[test]
fn every_showcase_scene_reads_cleanly_except_the_messy_one() {
    for (ask, reply) in crate::ui::SHOWCASE.iter() {
        let kinds = kinds(reply);
        assert!(!kinds.is_empty(), "{ask}: nothing was read");
        let found = problems(reply);
        if *ask == "Quick facts about Zig" {
            assert!(!found.is_empty(), "the messy scene should show problems");
        } else {
            assert!(found.is_empty(), "{ask}: {found:?}");
        }
    }
}

#[test]
fn a_choice_can_start_unselected_for_a_quiz() {
    use std::collections::HashMap;
    let reply = "```ui\ncard \"Q\"\n  choose a \"Pick\" \"X\" \"Y\" start=none\n  choose b \"Pick\" \"X\" \"Y\"\n  choose c \"Pick\" \"X\" \"Y\" start=Y\n  toggle t \"On\" start=on\n  slider s \"S\" 0 10 start=7\n```";
    let Part::Surface(nodes) = &split(reply)[0] else {
        panic!("no surface");
    };
    let mut values = HashMap::new();
    crate::surface::defaults(nodes, &mut values);
    assert_eq!(values["a"], "");
    assert_eq!(values["b"], "X");
    assert_eq!(values["c"], "Y");
    assert_eq!(values["t"], "1");
    assert_eq!(values["s"], "7");
    assert!(problems(reply).is_empty(), "{:?}", problems(reply));
}

#[test]
fn an_unknown_element_in_single_quotes_shows_its_words_not_its_quotes() {
    let reply = "```ui\ncard 'A'\n  mystery 'one' 'two'\n```";
    assert_eq!(args(reply, "Text"), [["one two"]]);
}

#[test]
fn a_callout_keeps_its_second_line_of_words() {
    let reply = "```ui\ncallout \"Pick\" \"Choose the Pixel\" tone=good\n```";
    assert_eq!(args(reply, "Callout"), [["Pick", "Choose the Pixel"]]);
}

#[test]
fn a_stat_keeps_its_trend_numbers() {
    let reply = "```ui\nstat \"Steps\" \"8,420\" \"+12%\" trend=\"4,5,6\"\n```";
    let nodes = parse("stat \"Steps\" \"8,420\" \"+12%\" trend=\"4,5,6\"\n");
    assert_eq!(nodes[0].trend.as_deref(), Some("4,5,6"));
    assert_eq!(args(reply, "Stat"), [["Steps", "8,420", "+12%"]]);
}

#[test]
fn a_reply_that_is_still_writing_its_interface_is_unfinished() {
    use crate::surface::unfinished;
    assert!(unfinished("Here.\n```ui\ncard \"A\"\n  stat \"B\" \"1\"\n"));
    assert!(!unfinished("Here.\n```ui\ncard \"A\"\n```\nDone."));
    assert!(!unfinished("No interface at all."));
    assert!(!unfinished("```rust\nfn main() {}\n"));
}

#[test]
fn numbers_nobody_gave_are_flagged_after_a_tool_was_used() {
    use crate::surface::unsupported;
    let reply = "```ui\nstat \"Battery\" \"87%\"\nstat \"Free\" \"512 GB\"\n```";
    let note = unsupported(reply, "How is my phone? battery: 87 percent").unwrap();
    assert!(note.contains("512"), "{note}");
    assert!(!note.contains("87"), "{note}");
    assert!(unsupported(reply, "battery 87% free 512 GB").is_none());
    assert!(unsupported("```ui\nstat \"Total\" \"{a * 2}\"\n```", "").is_none());
    assert!(unsupported("```ui\nstat \"Rank\" \"3\"\n```", "").is_none());
}

#[test]
fn a_request_for_a_quiz_or_comparison_gets_a_matching_example() {
    use crate::tools::example;
    for (ask, word) in [
        ("Quiz me on capitals", "choose"),
        ("Pixel 9 vs iPhone 16", "table"),
        ("Make a budget calculator", "slider"),
        ("Plan my week", "plan"),
        ("Set a pomodoro timer", "timer"),
    ] {
        let text = example(ask).unwrap_or_default();
        assert!(text.contains(word), "{ask}: {text}");
        let block = text.split("```ui\n").nth(1).unwrap().split("```").next().unwrap();
        assert!(problems(&format!("```ui\n{block}```")).is_empty(), "{ask}");
    }
    assert!(example("What is 2 plus 2?").is_none());
}

#[test]
fn a_quiz_starts_unanswered_and_keeps_score() {
    use std::collections::HashMap;
    let reply = "```ui\ncard \"Q\"\n  choose a \"One\" \"X\" \"Y\" right=\"Y\" why=\"Because\"\n  choose b \"Two\" \"X\" \"Y\" right=\"X\"\n  stat \"Score\" \"{score} of {questions}\"\n```";
    assert!(problems(reply).is_empty(), "{:?}", problems(reply));
    let Part::Surface(nodes) = &split(reply)[0] else {
        panic!("no surface");
    };
    let mut values = HashMap::new();
    crate::surface::defaults(nodes, &mut values);
    assert_eq!((values["a"].as_str(), values["b"].as_str()), ("", ""));
    values.insert("a".into(), "Y".into());
    values.insert("b".into(), "Y".into());
    crate::surface::live(nodes, &mut values);
    assert_eq!(crate::surface::fill("{score} of {questions}", &values), "1 of 2");
}

#[test]
fn big_numbers_get_separators_and_small_ones_do_not() {
    use crate::surface::grouped;
    assert_eq!(grouped("1234567"), "1,234,567");
    assert_eq!(grouped("$4000.1234"), "$4,000.1234");
    assert_eq!(grouped("999"), "999");
}

#[test]
fn a_sum_that_cannot_be_worked_out_is_sent_back() {
    let card = |sum: &str| {
        format!("```ui\ncard \"Savings\"\n  slider amount \"Deposit\" 100 500 200\n  slider rate \"Rate\" 1 15 5\n  stat \"Value\" \"${{{sum}}}\"\n```")
    };
    for good in [
        "round(amount * ((1 + rate/1200)**120 - 1) / (rate/1200), 2)",
        "if(amount > 100, amount - 100, 0) / (amount - rate)",
        "amount",
    ] {
        assert!(problems(&card(good)).is_empty(), "{good}: {:?}", problems(&card(good)));
    }
    for bad in ["round(amount * ((1 + rate/1200)**120 - 1)) / (rate/1200), 2)", "amount * / 2", "sum(amount)"] {
        assert_eq!(problems(&card(bad)).len(), 1, "{bad}");
    }
}

#[test]
fn a_fact_is_read_the_same_with_or_without_quotes() {
    use crate::surface::pair;
    for (line, want) in [
        ("Where: Paris", ("Where", "Paris")),
        ("\"Where\": Paris", ("Where", "Paris")),
        ("\"Where\": \"Paris\"", ("Where", "Paris")),
        ("\"Where\" \"Paris\"", ("Where", "Paris")),
        ("- Where: \"Paris\"", ("Where", "Paris")),
        ("\"Time: local\" = 10:30", ("Time: local", "10:30")),
        ("Folder: C:\\Users\\sara", ("Folder", "C:\\Users\\sara")),
        ("Said: \"yes\" and \"no\"", ("Said", "\"yes\" and \"no\"")),
    ] {
        assert_eq!(pair(line), Some(want), "{line}");
    }
    assert_eq!(pair("nothing here"), None);
}

#[test]
fn a_file_keeps_its_whole_path_however_it_is_written() {
    let path = "/storage/emulated/0/WhatsApp Documents/Resident ID.pdf";
    for line in [
        format!("file \"{path}\" \"Resident ID\" on=\"Pixel 9 Pro\""),
        format!("file '{path}' 'Resident ID' on=\"Pixel 9 Pro\""),
        format!("file {path} \"Resident ID\" on=\"Pixel 9 Pro\""),
        format!("- file \"{path}\" \"Resident ID\" device=\"Pixel 9 Pro\""),
    ] {
        let nodes = parse(&line);
        assert_eq!(format!("{:?}", nodes[0].kind), "File", "{line}");
        assert_eq!(nodes[0].args, [path, "Resident ID"], "{line}");
        assert_eq!(nodes[0].on, "Pixel 9 Pro", "{line}");
    }
    assert_eq!(args("```ui\ncard \"A\"\n  file saved on the desktop\n```", "Text"), [["file saved on the desktop"]]);
    assert!(!problems("```ui\ncard \"A\"\n  file \"\" \"Resident ID\"\n```").is_empty());
}

#[test]
fn how_to_show_a_file_is_told_once_and_only_when_files_were_found() {
    use crate::tools::{ToolCall, file_guide};
    let find = ToolCall::FindFiles { query: "lease".into(), part: 1 };
    let guide = file_guide(&find, "- Documents/lease.pdf (2 MB)", |_| false).unwrap();
    assert!(file_guide(&find, "- Documents/lease.pdf (2 MB)", |told| told == guide).is_none());
    assert!(file_guide(&find, "Nothing was found.", |_| false).is_none());
    assert!(file_guide(&ToolCall::OpenFile { path: "a/b.pdf".into() }, "Opened a/b.pdf", |_| false).is_none());
    assert_eq!(args(guide, "File"), [["full/path/report.pdf", "What it is"]]);
    assert!(problems(guide).is_empty());
}
