use super::*;
use crate::routines::{Routine, Start};

const ROUNDS: usize = 3;
const NAMED: usize = 20;

#[derive(Default)]
pub(super) struct AfterWork {
    rounds: usize,
    checked: HashSet<(String, String)>,
}

fn covers(place: &str, path: &str) -> bool {
    crate::bench::inner(path).is_none() && crate::files::within(place, path)
}

fn order(checks: &[Routine], paths: &[&str]) -> String {
    let checks: Vec<String> = checks.iter().map(|one| format!("- {}: {}", one.name, one.ask)).collect();
    let more = paths.len().saturating_sub(NAMED);
    let mut files = paths[..paths.len() - more].join(", ");
    if more > 0 {
        files.push_str(&format!(" and {more} more"));
    }
    format!(
        "The user wants this done each time you have changed files:\n{}\n\nYou changed {files}. Do it now with your tools, not in words. If it shows that your change broke something, correct that. Then write the whole answer to the user again, with what came out.",
        checks.join("\n")
    )
}

impl AfterWork {
    fn next(&mut self, blocks: &[UiBlock], routines: &[Routine]) -> Option<(Vec<Routine>, String)> {
        if self.rounds >= ROUNDS {
            return None;
        }
        let saved = |block: &UiBlock| block.undoes().into_iter().map(|one| (one.path, one.written));
        let now: HashSet<(String, String)> = blocks.iter().flat_map(saved).collect();
        let mut paths: Vec<&str> = now.difference(&self.checked).map(|(path, _)| path.as_str()).collect();
        paths.sort_unstable();
        paths.dedup();
        let wanted = |one: &&Routine| {
            matches!(&one.start, Start::Work(place) if one.on && paths.iter().any(|path| covers(place, path)))
        };
        let checks: Vec<Routine> = routines.iter().filter(wanted).cloned().collect();
        if checks.is_empty() {
            return None;
        }
        let order = order(&checks, &paths);
        self.rounds += 1;
        self.checked = now;
        Some((checks, order))
    }
}

impl Worker {
    pub(super) fn after_work(&self, after: &mut AfterWork) -> Option<String> {
        let routines = self.state.read().settings.routines.clone();
        let blocks = self.turn.progress.lock().blocks.clone();
        let (checks, order) = after.next(&blocks, &routines)?;
        self.publish(|p| {
            for one in &checks {
                p.steps.push(AgentStep::finished(StepKind::Routine, format!("Your routine “{}”", one.name), Some(one.ask.clone()), true, None));
            }
        });
        Some(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_covers_its_folder_or_kind_of_file_and_never_drafts() {
        for (place, path, wanted) in [
            ("", "Documents/a.txt", true),
            ("Documents/shop", "Documents/shop/src/a.rs", true),
            ("documents/shop", "Documents/shop", true),
            ("Documents/shop", "Documents/shopping.txt", false),
            ("*.rs", "Documents/shop/src/a.rs", true),
            ("*.rs", "Documents/shop/a.txt", false),
            ("", "@bench/a.rs", false),
            ("*.rs", "@bench/a.rs", false),
            ("@bench", "@bench/a.rs", false),
        ] {
            assert_eq!(covers(place, path), wanted, "{place} {path}");
        }
    }

    #[test]
    fn a_long_list_of_files_is_cut_short() {
        let paths: Vec<String> = (0..25).map(|at| format!("a{at}.rs")).collect();
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let told = order(&[Routine::new("Tests", "Run the tests", Start::Work(String::new()))], &paths);
        assert!(told.contains("- Tests: Run the tests") && told.contains("a19.rs and 5 more") && !told.contains("a20.rs"));
    }

    #[test]
    fn a_check_runs_again_only_after_new_changes_and_three_times_at_most() {
        let saved = |path: &str, written: &str| UiBlock::Saved { path: path.into(), written: written.into(), before: None };
        let mut off = Routine::new("Off", "Not this", Start::Work(String::new()));
        off.on = false;
        let routines = [
            Routine::new("Tests", "Run the tests", Start::Work("Documents/shop".into())),
            Routine::new("Pages", "Look at the page", Start::Work("*.html".into())),
            Routine::new("Morning", "Read the news", Start::Time),
            off,
        ];
        let mut after = AfterWork::default();
        assert!(after.next(&[], &routines).is_none());
        assert!(after.next(&[saved("Documents/other/a.rs", "1")], &routines).is_none());
        let mut blocks = vec![saved("Documents/shop/a.rs", "1")];
        for round in 1..=3 {
            let (checks, order) = after.next(&blocks, &routines).unwrap();
            assert_eq!(checks.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["Tests"]);
            assert!(order.contains("Documents/shop/a.rs") && !order.contains("news"), "{order}");
            assert!(after.next(&blocks, &routines).is_none());
            blocks.push(saved("Documents/shop/a.rs", &format!("{}", round + 1)));
        }
        assert!(after.next(&blocks, &routines).is_none());
    }
}
