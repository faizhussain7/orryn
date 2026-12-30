use super::{ToolOutput, plain_output};
use crate::genui::UiBlock;
use crate::photo;
use crate::state::SharedState;

pub(super) fn run(id: &str, title: &str, state: &SharedState) -> ToolOutput {
    let Some((name, bytes)) = state.read().personal.photo(id) else {
        return plain_output("No photo saved", false, "That photo is no longer saved in Personalize.".into());
    };
    ToolOutput {
        summary_label: format!("Showed {title}"),
        detail: "Personalize".into(),
        ok: true,
        llm_context: "The photo is in the chat now and the user sees it. You have not seen it yourself, so do not describe it. Say it is here in one short sentence.".into(),
        fallback_reply: "Here is the photo.".into(),
        ui_blocks: vec![UiBlock::Gallery { title: title.to_string(), items: vec![photo::attached(name, bytes)] }],
    }
}
