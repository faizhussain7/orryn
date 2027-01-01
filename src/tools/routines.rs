use chrono::Local;

use super::{Access, Approval, Check, Run, ToolOutput, commands, plain_output};
use crate::routines::{Routine, Start, Watch, keep, put, said};
use crate::state::{AppSettings, SharedState};
use crate::{browse, reader};

const LONGEST_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub name: String,
    pub task: String,
    pub when: String,
}

enum Act {
    List,
    Off(Routine),
    Set(Routine),
}

fn failed(problem: impl Into<String>) -> ToolOutput {
    plain_output("The routine was not set", false, problem.into())
}

fn told(routine: &Routine) -> String {
    let task = if routine.ask.is_empty() { "only a notification" } else { &routine.ask };
    format!("- {}{}: {}: {task}", routine.name, if routine.on { "" } else { " (off)" }, routine.when())
}

fn forgets(routine: &Routine) -> Option<String> {
    let timed = !matches!(routine.start, Start::Change(_) | Start::Work(_));
    let page = reader::urls_in(&routine.ask).into_iter().next().or_else(|| routine.ask.split_whitespace().find_map(browse::site_named).map(str::to_string));
    let page = page.filter(|_| timed)?;
    Some(format!(" Each run starts new and does not know how {page} was before. If the user wants to hear when it changes, set “{}” again with when “change: {page}”.", routine.name))
}

impl Wish {
    pub fn lists(&self) -> bool {
        ["list", "show", ""].contains(&self.when.trim().to_ascii_lowercase().as_str()) && self.task.trim().is_empty()
    }

    fn ends(&self) -> bool {
        ["off", "stop", "delete", "remove", "end"].contains(&self.when.trim().to_ascii_lowercase().as_str())
    }

    pub fn label(&self) -> String {
        if self.lists() {
            "Looking at your routines…".into()
        } else if self.ends() {
            format!("Turning off “{}”…", self.title())
        } else {
            format!("Setting “{}”…", self.title())
        }
    }

    fn title(&self) -> String {
        match self.name.trim() {
            "" => self.task.trim().chars().take(LONGEST_NAME).collect(),
            name => name.into(),
        }
    }

    fn known<'a>(&self, routines: &'a [Routine]) -> Option<&'a Routine> {
        let name = self.title().trim().to_lowercase();
        routines.iter().find(|one| one.name.trim().to_lowercase() == name)
    }

    fn act(&self, routines: &[Routine]) -> Result<Act, String> {
        if self.lists() {
            return Ok(Act::List);
        }
        let known = self.known(routines);
        if self.ends() {
            let names: Vec<&str> = routines.iter().map(|one| one.name.as_str()).collect();
            return known.cloned().map(Act::Off).ok_or_else(|| format!("There is no routine with that name. There are: {}", names.join(", ")));
        }
        let read = said::read(&self.when, Local::now())?;
        let (name, task) = (self.title(), self.task.trim());
        if name.is_empty() {
            return Err("Give the routine a name".into());
        }
        if task.is_empty() && matches!(read.start, Start::Work(_)) {
            return Err("Say in task what to do after the work".into());
        }
        let mut made = Routine { at: read.at, days: read.days, ..Routine::new(&name, task, read.start.settled()?) };
        if let Some(known) = known {
            made.id.clone_from(&known.id);
            made.device.clone_from(&known.device);
        }
        Ok(Act::Set(made))
    }

    pub(super) fn check(&self, access: Access, outside: bool, settings: &AppSettings) -> Check {
        let act = match self.act(&settings.routines) {
            Ok(act) => act,
            Err(problem) => return Check::Refuse(failed(problem)),
        };
        let free = access == Access::Full && !outside;
        let note = outside.then(|| "This reply has read a file or web page, so check that this is what you want.".to_string());
        let ask = |title, text, accept, note| {
            Check::Ask(Approval { id: 0, title, text, note, accept, always: None, rest: true, choices: Vec::new(), steps: Vec::new() })
        };
        match act {
            Act::List => Check::Go,
            Act::Off(_) if free => Check::Go,
            Act::Off(routine) => ask("Turn off this routine?", format!("{}\n{}", routine.name, routine.when()), "Turn off", note),
            Act::Set(routine) => {
                let command = match &routine.start {
                    Start::Change(Watch::Command(command)) => Some(command),
                    Start::Change(watch) if watch.barred(settings) => return Check::Refuse(failed("The user's rules keep Orryn away from that")),
                    _ => None,
                };
                let checked = command.map(|command| commands::check(&Run::plain(command), access, outside, settings));
                let (free, note) = match checked {
                    Some(Check::Refuse(out)) => return Check::Refuse(out),
                    Some(Check::Ask(asked)) => (false, Some(asked.note.unwrap_or_else(|| "The command runs again and again to see if its result changes.".into()))),
                    _ => (free, note),
                };
                if free {
                    return Check::Go;
                }
                let task = if routine.ask.is_empty() { "You get a notification." } else { &routine.ask };
                let title = if self.known(&settings.routines).is_some() { "Change this routine?" } else { "Set this routine?" };
                ask(title, format!("{}\n{}\n\n{task}", routine.name, routine.when()), "Set", note)
            }
        }
    }

    pub fn run(&self, state: &SharedState) -> ToolOutput {
        let act = match self.act(&state.read().settings.routines) {
            Ok(act) => act,
            Err(problem) => return failed(problem),
        };
        match act {
            Act::List => {
                let all: Vec<String> = state.read().settings.routines.iter().map(told).collect();
                let text = if all.is_empty() { "There are no routines yet.".to_string() } else { format!("The user's routines:\n{}", all.join("\n")) };
                plain_output("Looked at your routines", true, text)
            }
            Act::Off(routine) => {
                {
                    let mut state = state.write();
                    if let Some(one) = state.settings.routines.iter_mut().find(|one| one.id == routine.id) {
                        one.on = false;
                    }
                    state.save_settings();
                }
                keep::hurry();
                plain_output(&format!("Turned off “{}”", routine.name), true, format!("The routine “{}” is off now. It is still in Settings, Routines.", routine.name))
            }
            Act::Set(routine) => {
                let (name, when) = (routine.name.clone(), routine.when());
                let forgets = forgets(&routine).unwrap_or_default();
                let closed = {
                    let mut state = state.write();
                    put(&mut state.settings.routines, routine);
                    state.save_settings();
                    state.settings.run_closed
                };
                keep::hurry();
                let closed = if closed { "" } else { " It runs only while Orryn is open." };
                plain_output(&format!("Set “{name}”"), true, format!("The routine “{name}” is set. {when}.{closed} It can be changed in Settings, Routines.{forgets}"))
            }
        }
    }
}
