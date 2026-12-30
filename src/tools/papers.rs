use std::collections::HashSet;

use serde_json::{Value, json};

use super::{ToolCall, ToolOutput, plain_output};
use crate::genui::UiBlock;
use crate::personal::papers::{KEPT, TOOL};
use crate::personal::{Personal, desk};
use crate::state::{OrrynState, SharedState};

const LISTED: usize = 24;

#[derive(Debug, Clone, Default)]
pub struct Kept {
    all: Vec<(String, String)>,
    hidden: bool,
}

fn words(text: &str) -> HashSet<String> {
    let lower = text.to_lowercase();
    lower.split(|c: char| !c.is_alphanumeric()).filter(|word| word.chars().count() > 1).map(str::to_string).collect()
}

impl Kept {
    pub fn of(state: &OrrynState) -> Self {
        let on = state.settings.use_personal && !state.personal.locked;
        Self { all: if on { state.personal.titles() } else { Vec::new() }, hidden: false }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn hidden(self) -> Self {
        Self { hidden: true, ..self }
    }

    fn listed(&self) -> String {
        let titles: Vec<&str> = self.all.iter().take(LISTED).map(|(_, title)| title.as_str()).collect();
        titles.join(", ")
    }

    pub fn schema(&self) -> Value {
        let (which, list) = if self.hidden {
            (json!({ "type": "string", "description": "What it is and whose it is, in English" }), "their ID, passport, licence and other papers".into())
        } else {
            let titles: Vec<&str> = self.all.iter().take(LISTED).map(|(_, title)| title.as_str()).collect();
            (json!({ "type": "string", "enum": titles }), self.listed())
        };
        super::added::function(
            TOOL,
            &format!(
                "Opens a document the user saved in Orryn on the screen at once: {list}. Use it, and not a search of files, when they want to see one of these or ask what is written on it."
            ),
            json!({
                "type": "object",
                "properties": {
                    "which": which,
                    "read": { "type": "boolean", "description": "True only for a question about the name, number or expiry date on it" }
                },
                "required": ["which"]
            }),
        )
    }

    pub fn asked(&self, which: &str, read: bool) -> Result<ToolCall, String> {
        let wanted = which.trim().to_lowercase();
        let same = self.all.iter().find(|(_, title)| title.to_lowercase() == wanted);
        let found = same.or_else(|| self.close(&wanted)).or_else(|| self.all.first().filter(|_| self.all.len() == 1));
        match found {
            Some((id, title)) => Ok(ToolCall::SavedDocument { id: id.clone(), title: title.clone(), read }),
            None if self.hidden => Err("Nothing was opened. Ask the user which document they mean and whose it is.".into()),
            None => Err(format!("Nothing was opened. The saved documents are: {}. Send the exact name of one.", self.listed())),
        }
    }

    fn close(&self, wanted: &str) -> Option<&(String, String)> {
        let wanted = words(wanted);
        let scored = self.all.iter().map(|one| (words(&one.1).intersection(&wanted).count(), one));
        let best = scored.clone().map(|(score, _)| score).max().filter(|score| *score > 0)?;
        let mut top = scored.filter(|(score, _)| *score == best).map(|(_, one)| one);
        let shortest = top.clone().min_by_key(|(_, title)| words(title).len())?;
        let size = words(&shortest.1).len();
        let alone = top.clone().filter(|(_, title)| words(title).len() == size).count() == 1;
        if alone { Some(shortest) } else { top.next().filter(|_| top.next().is_none()) }
    }

    pub fn fits(&self, query: &str) -> Option<String> {
        let query = words(query);
        let fits = |title: &str| {
            let kind = words(title.split(" (").next().unwrap_or(title));
            !kind.is_empty() && kind.is_subset(&query)
        };
        let found: Vec<&str> = self.all.iter().map(|(_, title)| title.as_str()).filter(|title| fits(title)).collect();
        (!found.is_empty()).then(|| {
            let named = if self.hidden { "It".into() } else { found.join(", ") };
            format!("\n\n{named} is saved in My documents. Open it with {TOOL}, there is no need to search further.")
        })
    }
}

fn card(personal: &Personal, id: &str, title: &str) -> Vec<UiBlock> {
    let today = chrono::Local::now().date_naive();
    let standing = personal.paper(id).and_then(|paper| paper.standing(today)).unwrap_or_default();
    vec![UiBlock::Files { title: "My documents".into(), rows: vec![(format!("{KEPT}{title}"), standing)] }]
}

pub(super) fn run(id: &str, title: &str, read: bool, state: &SharedState) -> ToolOutput {
    let state = state.read();
    let personal = &state.personal;
    let Some(paper) = personal.paper(id) else {
        return plain_output("Not saved any more", false, format!("\"{title}\" is no longer in My documents."));
    };
    let ui_blocks = card(personal, id, title);
    if read {
        let owner = personal.owner(paper).unwrap_or("the user");
        return ToolOutput {
            summary_label: format!("Read {title}"),
            detail: "My documents".into(),
            ok: true,
            llm_context: format!("What is saved about this document. Give only what was asked.\n{}", paper.facts(owner)),
            fallback_reply: paper.facts(owner),
            ui_blocks,
        };
    }
    if paper.copies.is_empty() {
        let text = format!("\"{title}\" is saved without a scan, so there is nothing to show. The user can add one under Personalize.");
        return ToolOutput { ui_blocks, ..plain_output("No scan saved", false, text) };
    }
    desk::show(id);
    ToolOutput {
        summary_label: format!("Opened {title}"),
        detail: "My documents".into(),
        ok: true,
        llm_context: format!("{title} is open on the user's screen now, and a card for it is in the chat. Say so in one short sentence and add nothing else."),
        fallback_reply: format!("Here is your {title}."),
        ui_blocks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(titles: &[&str]) -> Kept {
        let all = titles.iter().enumerate().map(|(at, title)| (at.to_string(), (*title).to_string())).collect();
        Kept { all, hidden: false }
    }

    fn found(kept: &Kept, which: &str) -> Option<String> {
        match kept.asked(which, false) {
            Ok(ToolCall::SavedDocument { title, .. }) => Some(title),
            _ => None,
        }
    }

    #[test]
    fn the_right_document_is_found_from_loose_words() {
        let all = kept(&["Resident ID", "Passport", "Passport (Omar Khan)", "Passport (Lina)", "Certificate"]);
        for (which, title) in [
            ("Resident ID", "Resident ID"),
            ("my resident id", "Resident ID"),
            ("passport", "Passport"),
            ("Omar's passport", "Passport (Omar Khan)"),
            ("passport of lina", "Passport (Lina)"),
        ] {
            assert_eq!(found(&all, which).as_deref(), Some(title), "{which}");
        }
        assert_eq!(found(&all, "tax form"), None);
        assert_eq!(found(&kept(&["Passport"]), "الجواز").as_deref(), Some("Passport"));
        assert_eq!(found(&kept(&["Passport (Omar)", "Passport (Lina)"]), "passport"), None);
    }

    #[test]
    fn a_cloud_model_without_consent_gets_no_names() {
        let hidden = kept(&["Passport (Omar Khan)", "Visa"]).hidden();
        assert!(!hidden.schema().to_string().contains("Omar"));
        assert!(!hidden.asked("house", false).unwrap_err().contains("Omar"));
        assert!(!hidden.fits("visa scan").unwrap().contains("Visa"));
    }

    #[test]
    fn a_file_search_points_to_the_saved_document() {
        let all = kept(&["Resident ID", "Passport (Omar Khan)"]);
        assert!(all.fits("resident id card").unwrap().contains("Resident ID"));
        assert!(all.fits("passport omar").is_some());
        assert!(all.fits("resident report").is_none() && all.fits("").is_none());
    }
}
