use std::time::Duration;

use super::{PHONE, Work, doing, failed, reach, report, screen_id, screens, show};
use crate::browse;
use crate::genui::UiBlock;
use crate::tools::{ToolCall, ToolOutput};

const CLEARED: Duration = Duration::from_millis(220);

fn kind(bytes: &[u8]) -> &'static str {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Jpeg) => "jpg",
        _ => "png",
    }
}

fn taken(app: &str) -> Result<Vec<u8>, String> {
    if app == browse::ID {
        return browse::host::shot();
    }
    let seen = show::aside(true);
    if seen && !PHONE {
        std::thread::sleep(CLEARED);
    }
    let taken = screens::taken(app);
    show::aside(false);
    taken
}

pub fn take(call: &ToolCall, to: &str, work: &mut Work) -> ToolOutput {
    let toward = work.toward.take().filter(|_| !to.is_empty());
    if toward.is_some() {
        work.watch.begin(&work.stop);
    }
    show::say(&doing(call));
    let app = Some(screen_id()).filter(|id| work.apps.contains(id)).unwrap_or_default();
    let bytes = match taken(&app) {
        Err(_) if !app.is_empty() && !PHONE && app != browse::ID => taken(""),
        taken => taken,
    };
    let made = bytes.and_then(|bytes| crate::photo::large(&bytes).map(|shown| (bytes, shown)));
    let (bytes, shown) = match made {
        Ok(made) => made,
        Err(problem) => {
            show::lost(&problem);
            return failed(format!("No screenshot was taken: {}.", problem.trim_end_matches('.')));
        }
    };
    let name = format!("Screenshot {}.{}", chrono::Local::now().format("%Y-%m-%d %H-%M-%S"), kind(&bytes));
    let kept = screens::keep(&bytes, &name);
    let place = match &kept {
        Ok(kept) => format!("It is saved as {}.", kept.place),
        Err(problem) => format!("It could not be saved to the pictures: {}.", problem.trim_end_matches('.')),
    };
    let picture = UiBlock::Gallery { title: "Screenshot".into(), items: vec![crate::photo::attached(name, shown)] };
    let told = format!("The screenshot was taken and the user sees it in the chat now. {place} You have not seen it yourself.");
    let mut output = match (toward, kept) {
        (None, _) => {
            work.trail.fumble();
            work.well = true;
            ToolOutput {
                summary_label: "Took a screenshot".into(),
                detail: String::new(),
                ok: true,
                llm_context: told,
                fallback_reply: format!("Here is the screenshot. {place}"),
                ui_blocks: Vec::new(),
            }
        }
        (Some(_), Err(problem)) => failed(format!("{told} It was not handed to {to}: {problem}")),
        (Some(app), Ok(kept)) => {
            reach(call, work);
            if work.stopped() {
                return failed("Stopped before the screenshot was handed over.");
            }
            match screens::hand(&app, &kept) {
                Ok(screen) => {
                    work.meet(&app, &screen);
                    work.goal = format!("send the screenshot with {}", app.name);
                    let next = if PHONE {
                        format!("{} has it now. Choose who gets it, then send it.", app.name)
                    } else {
                        format!(
                            "It is on the clipboard and {} is open. Go to the right person or message, tap the text field, press {}+v there, see that the picture is in, then send it.",
                            app.name,
                            if cfg!(target_os = "macos") { "cmd" } else { "ctrl" }
                        )
                    };
                    report(work, screen, format!("Took a screenshot for {}", app.name), &format!("{place} {next}"), true)
                }
                Err(problem) => {
                    show::lost(&problem);
                    failed(format!("{told} It could not be handed to {}: {}.", app.name, problem.trim_end_matches('.')))
                }
            }
        }
    };
    output.ui_blocks.push(picture);
    output
}
