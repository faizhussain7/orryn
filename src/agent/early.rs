use std::thread::JoinHandle;

use super::*;

const MOST: usize = 4;

enum Ahead {
    Look(JoinHandle<(ToolOutput, u64)>),
    Links(JoinHandle<reader::Links>),
}

#[derive(Default)]
pub(super) struct Early(HashMap<usize, Ahead>);

fn quiet(call: &ToolCall) -> bool {
    call.only_looks() && !call.on_screen() && !call.acts()
}

impl Early {
    pub fn look(&mut self, at: usize) -> Option<(ToolOutput, u64)> {
        match self.0.remove(&at)? {
            Ahead::Look(looking) => looking.join().ok(),
            Ahead::Links(_) => None,
        }
    }

    pub fn links(&mut self, at: usize) -> Option<reader::Links> {
        match self.0.remove(&at)? {
            Ahead::Links(reading) => reading.join().ok(),
            Ahead::Look(_) => None,
        }
    }
}

impl Worker {
    pub(super) fn look_ahead(
        &self,
        early: &mut Early,
        at: usize,
        coming: &[Option<ToolCall>],
        read: &Read,
        about: &str,
        ready: impl Fn(&ToolCall) -> bool,
    ) {
        let row: Vec<(usize, &ToolCall)> = coming
            .iter()
            .enumerate()
            .skip(at)
            .map_while(|(at, call)| Some((at, call.as_ref().filter(|call| quiet(call))?)))
            .take(MOST)
            .collect();
        if row.len() < 2 || early.0.contains_key(&at) {
            return;
        }
        let coming = row.iter().find_map(|(_, call)| match call {
            ToolCall::Skill { name, .. } => Some(name.as_str()),
            _ => None,
        });
        let private = read.private || row.iter().any(|(_, call)| call.private());
        for (at, call) in row {
            let asks = self.concern(call, call.online(), false, read).is_some();
            let kept = holds(call, call.online()).is_some_and(|kind| !self.sends_freely(kind));
            let within = self.within(call, call.online(), coming);
            if asks || kept || !within || early.0.contains_key(&at) || !ready(call) {
                continue;
            }
            let ahead = match call {
                ToolCall::ReadPage { urls, find, .. } if !private => {
                    let (urls, about) = (urls.clone(), looking_for(find, about));
                    Ahead::Links(std::thread::spawn(move || reader::open_all(&urls, &about)))
                }
                _ if call.online() => continue,
                _ => {
                    let (call, state, session) = (call.clone(), self.state.clone(), self.session.clone());
                    let far = self.gate.outside();
                    Ahead::Look(std::thread::spawn(move || {
                        let _bench = crate::bench::of(Some(&session), far);
                        let start = Instant::now();
                        let out = tools::run_model_tool(&call, &state, &session);
                        (out, start.elapsed().as_millis() as u64)
                    }))
                }
            };
            early.0.insert(at, ahead);
        }
    }
}

pub(super) fn looking_for(find: &str, prompt: &str) -> String {
    if find.is_empty() { prompt.to_string() } else { format!("{find}\n{prompt}") }
}
