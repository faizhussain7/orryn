use super::{Access, Approval, Check, DevicePerm, ToolOutput, check_permission, permission_refused, plain_output, with_files};
use crate::bench;
use crate::files::{self, Changes, Copied, Differs, What};
use crate::genui::UiBlock;
use crate::state::AppSettings;

const LISTED: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Copy,
    Changes,
    Keep,
}

impl Act {
    pub const NAMES: [&str; 3] = ["copy", "changes", "keep"];

    pub fn named(name: &str) -> Option<Self> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "copy" | "try" => Self::Copy,
            "changes" | "diff" | "compare" => Self::Changes,
            "keep" | "apply" => Self::Keep,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct Trial {
    pub act: Act,
    pub folder: String,
}

pub(super) fn word(what: What) -> &'static str {
    match what {
        What::Made => "New",
        What::Changed => "Changed",
        What::Removed => "Removed",
        What::Folder => "Folder",
    }
}

fn listed(all: &[Differs]) -> String {
    let mut lines: Vec<String> = all
        .iter()
        .take(LISTED)
        .map(|one| format!("- {}: {}{}", word(one.what), one.path, if one.clash { " (the original was changed too)" } else { "" }))
        .collect();
    if all.len() > LISTED {
        lines.push(format!("- and {} more", all.len() - LISTED));
    }
    lines.join("\n")
}

fn files_of(count: usize) -> String {
    if count == 1 { "1 file".into() } else { format!("{count} files") }
}

fn failed(problem: String) -> ToolOutput {
    plain_output("Could not use the copy", false, problem)
}

impl Trial {
    pub fn label(&self) -> String {
        let name = self.folder.trim_end_matches('/').rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("a folder");
        match self.act {
            Act::Copy => format!("Making a copy of \"{name}\" to try it in…"),
            Act::Changes => format!("Looking at what changed in the copy of \"{name}\"…"),
            Act::Keep => format!("Keeping the changes from the copy of \"{name}\"…"),
        }
    }

    fn found(&self, settings: &AppSettings) -> Result<(String, Copied, Vec<Differs>), String> {
        let chat = bench::chat()?;
        let (copy, all) = files::differs(&chat, &self.folder)?;
        let all = all.into_iter().filter(|one| settings.house.folder(&format!("{}/{}", copy.from, one.path)) != Some(false)).collect();
        Ok((chat, copy, all))
    }

    pub fn origin(&self) -> Option<String> {
        match self.act {
            Act::Copy => files::place(&self.folder),
            Act::Changes => None,
            Act::Keep => files::copy_named(&bench::chat().ok()?, &self.folder).map(|copy| copy.from),
        }
    }

    pub(super) fn check(&self, access: Access, outside: bool, settings: &AppSettings) -> Check {
        if !check_permission(DevicePerm::Files) && !permission_refused(DevicePerm::Files) {
            return Check::Refuse(with_files(|| Err("Files access is needed".into())));
        }
        if self.act != Act::Keep {
            return Check::Go;
        }
        let (copy, all) = match self.found(settings) {
            Ok((_, copy, all)) => (copy, all),
            Err(problem) => return Check::Refuse(failed(problem)),
        };
        if all.is_empty() {
            return Check::Refuse(failed(format!("Nothing in {} differs from {}, so there is nothing to keep.", copy.place(), copy.from)));
        }
        let clashes = all.iter().filter(|one| one.clash).count();
        let removes = all.iter().any(|one| one.what == What::Removed);
        let free = match access {
            Access::Full => true,
            Access::Run => clashes == 0 && !removes && !outside,
            _ => false,
        };
        if free {
            return Check::Go;
        }
        let note = match clashes {
            0 => "The old versions are kept, so you can undo this.".to_string(),
            count => format!("{} changed in the real folder after the copy was made. Keeping replaces that, and Undo brings it back.", files_of(count)),
        };
        Check::Ask(Approval {
            id: 0,
            title: "Keep these changes?",
            text: format!("In {}\n\n{}", copy.from, listed(&all)),
            note: Some(note),
            accept: "Keep",
            always: None,
            rest: true,
            choices: Vec::new(),
            steps: Vec::new(),
        })
    }

    pub(super) fn run(&self, settings: &AppSettings) -> ToolOutput {
        let done = match self.act {
            Act::Copy => files::copy_in(&self.folder).map(|copy| made(&copy)),
            Act::Changes => self.found(settings).map(|(_, copy, all)| differing(copy, all)),
            Act::Keep => self.found(settings).and_then(|(chat, copy, all)| {
                let wanted: Vec<&str> = all.iter().map(|one| one.path.as_str()).collect();
                let changes = files::keep_from(&chat, &copy.name, |one| wanted.contains(&one.path.as_str()))?;
                Ok(kept(&copy.from, changes))
            }),
        };
        done.unwrap_or_else(failed)
    }
}

fn made(copy: &Copied) -> ToolOutput {
    let place = copy.place();
    ToolOutput {
        detail: copy.from.clone(),
        llm_context: format!(
            "Made a copy of {} with {} at {place}. Work only there: the file tools take paths such as {place}/name, and run_command takes {place} as its folder. The real folder stays as it is. When the work is done, call workbench with do changes and this copy, so that the user sees what differs and can keep it.",
            copy.from,
            files_of(copy.count())
        ),
        fallback_reply: format!("Made a copy of **{}** in the Workbench.", copy.from),
        ..plain_output("Made a copy to try it in", true, String::new())
    }
}

fn differing(copy: Copied, all: Vec<Differs>) -> ToolOutput {
    if all.is_empty() {
        return plain_output("The copy is the same", true, format!("Nothing in {} differs from {}.", copy.place(), copy.from));
    }
    let told = listed(&all);
    ToolOutput {
        detail: copy.from.clone(),
        llm_context: format!(
            "The user now sees this list on a card with Keep and Clear buttons and can pick the files. Tell them in a sentence what you did and whether it worked. Call workbench with do keep only if they told you to put it in place yourself.\n{told}"
        ),
        fallback_reply: format!("In the copy of **{}**:\n{told}", copy.from),
        ui_blocks: vec![UiBlock::Trial { name: copy.name, from: copy.from, files: all, over: false }],
        ..plain_output("Compared the copy", true, String::new())
    }
}

pub fn card(from: &str, changes: Changes) -> UiBlock {
    UiBlock::Changed { command: format!("Kept from the copy of {from}"), files: changes.files, left: changes.left }
}

fn kept(from: &str, changes: Changes) -> ToolOutput {
    let count = changes.files.len() + changes.left;
    ToolOutput {
        detail: from.to_string(),
        llm_context: format!("Kept {} in {from}. The user can put the old versions back with Undo.", files_of(count)),
        fallback_reply: format!("Kept {} in **{from}**.", files_of(count)),
        ui_blocks: vec![card(from, changes)],
        ..plain_output("Kept the changes", true, String::new())
    }
}
