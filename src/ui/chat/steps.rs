use std::time::Instant;

use rune::{El, Tx, col, el, icon, row};
use rune_kit::Kit;

use super::super::bits::{SPACE, TICK as MARK};
use super::super::motion::{MOVE, arrive, chevron, step as step_in, swap, unfold};
use super::super::theme::{Pal, icon_button, label, panel, strong};
use super::super::{App, cards, icons};
use super::asks::{answered, chosen};
use super::markdown;
use crate::agent::{self, AgentStep, StepKind, StepStatus};
use crate::chat::Message;

const TOLD: usize = 3;
const LONG: usize = 40;
const READING: &str = "Reading your question";
const WAITING: &str = "Waiting for you";

fn glyph(kind: StepKind) -> &'static rune::Icon {
    match kind {
        StepKind::Thought | StepKind::Note | StepKind::Generate => &icons::SPARK,
        StepKind::Vault => &icons::MEMORY,
        StepKind::Tool => &icons::TOOL,
        StepKind::Asked | StepKind::Said => &icons::CHAT,
        StepKind::Web => &icons::WEB,
        StepKind::File => &icons::FILE,
        StepKind::Model => &icons::MODELS,
        StepKind::Helper => &icons::HELPER,
        StepKind::Code => &icons::CODE,
        StepKind::Routine => &icons::ROUTINE,
    }
}

fn short_place(detail: &str) -> String {
    if !detail.starts_with("http") {
        return detail.to_string();
    }
    let rest = detail.split_once("//").map_or(detail, |(_, rest)| rest);
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    rest.trim_start_matches("www.").trim_end_matches('/').to_string()
}

fn took(ms: u64) -> String {
    match ms {
        0..10_000 => format!("{} s", ((ms as f32 / 100.0).round() / 10.0)),
        10_000..60_000 => format!("{} s", ms / 1000),
        _ => format!("{} min {} s", ms / 60_000, ms / 1000 % 60),
    }
}

fn plain(text: &str) -> &str {
    text.trim_end_matches('…')
}

fn spoken(step: &AgentStep) -> bool {
    step.kind == StepKind::Said
}

fn runs(step: &AgentStep) -> bool {
    step.status == StepStatus::Running && !spoken(step)
}

fn told(step: &AgentStep) -> bool {
    !step.inner && !spoken(step) && step.work() && !matches!(step.kind, StepKind::Thought | StepKind::Note)
}

fn lowered(text: &str) -> String {
    let mut letters = text.chars();
    match (letters.next(), letters.next()) {
        (Some(first), Some(second)) if first.is_uppercase() && second.is_lowercase() => first.to_lowercase().chain(text.chars().skip(1)).collect(),
        _ => text.to_string(),
    }
}

pub(super) fn sentence(steps: &[AgentStep]) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for step in steps.iter().filter(|step| told(step) && step.status != StepStatus::Failed) {
        let name = plain(&step.label);
        if !names.iter().any(|known| known == name) {
            names.push(name.to_string());
        }
    }
    let failed = steps.iter().filter(|step| !step.inner && step.status == StepStatus::Failed).count();
    let more = names.len().saturating_sub(TOLD);
    let mut parts: Vec<String> = names.into_iter().take(TOLD).enumerate().map(|(at, name)| if at == 0 { name } else { lowered(&name) }).collect();
    if more > 0 {
        parts.push(format!("{more} more"));
    }
    let mut words = match parts.split_last() {
        None if failed == 0 => return None,
        None => String::new(),
        Some((only, [])) => only.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    };
    let spent: u64 = steps.iter().filter(|step| !step.inner).filter_map(|step| step.elapsed_ms).sum();
    if !words.is_empty() && spent >= 100 {
        words.push_str(&format!(" in {}", took(spent)));
    }
    if failed > 0 {
        let part = format!("{failed} {} not work", if failed == 1 { "step did" } else { "steps did" });
        words = if words.is_empty() { part } else { format!("{words}. {part}") };
    }
    Some(words)
}

fn line(pal: &Pal, step: &AgentStep) -> El {
    let failed = step.status == StepStatus::Failed;
    let (mark, ink) = if failed { (&icons::ALERT, pal.danger) } else { (glyph(step.kind), pal.muted) };
    let detail = short_place(step.detail.as_deref().unwrap_or_default());
    let mut words = col().grow(1.0).min_w(0.0).gap(1.0).child(label(plain(&step.label), 13.0, pal.secondary).w_full().truncate());
    if !detail.is_empty() {
        words = words.child(label(detail, 12.0, pal.muted).w_full().truncate());
    }
    row()
        .w_full()
        .min_h(36.0)
        .gap(SPACE)
        .center_y()
        .child(row().w(MARK).shrink().center().child(icon(mark, 15.0).color(ink)))
        .child(words)
        .children(step.elapsed_ms.filter(|ms| *ms >= 100).map(|ms| label(took(ms), 12.0, pal.muted).shrink()))
}

fn entry(pal: &Pal, kit: &Kit, message: &Message, at: usize, step: &AgentStep, key: &str) -> El {
    let Some(output) = &step.output else {
        return line(pal, step);
    };
    let body = format!("{key}-step{at}-text");
    if step.kind == StepKind::Note {
        return col().w_full().pl(MARK + SPACE).py(4.0).child(markdown(kit, output.clone(), &body));
    }
    let id = message.id;
    let open = message.opened.contains(&at);
    let mut block = col().w_full().child(
        row()
            .key(format!("{key}-step{at}"))
            .role("button")
            .label(plain(&step.label))
            .focusable(true)
            .w_full()
            .gap(6.0)
            .center_y()
            .on_press(move |app: &mut App| {
                if let Some(m) = app.chat.messages.iter_mut().find(|m| m.id == id)
                    && !m.opened.remove(&at)
                {
                    m.opened.insert(at);
                }
            })
            .child(line(pal, step).grow(1.0).min_w(0.0))
            .child(chevron(pal, &format!("{key}-step{at}"), open)),
    );
    if open {
        let shown = if step.kind == StepKind::Thought {
            label(output.clone(), 13.0, pal.secondary).w_full().wrap_anywhere().selectable(true)
        } else {
            let whole = match step.detail.as_ref().filter(|detail| !output.contains(detail.as_str())) {
                Some(detail) => format!("{detail}\n\n{output}"),
                None => output.clone(),
            };
            markdown(kit, whole, &body)
        };
        block = block.child(
            col()
                .key(format!("{key}-step{at}-open"))
                .w_full()
                .pl(MARK + SPACE)
                .pb(10.0)
                .transition(unfold())
                .child(shown),
        );
    }
    block
}

fn trail(pal: &Pal, kit: &Kit, message: &Message, key: &str, past: bool) -> Vec<El> {
    let shown = |step: &AgentStep| !spoken(step) && !chosen(step) && !(past && runs(step));
    let steps = message.steps.iter().enumerate().filter(|(_, step)| shown(step));
    steps
        .map(|(at, step)| {
            col()
                .key(format!("{key}-line{at}"))
                .w_full()
                .pl(if step.inner { MARK } else { 0.0 })
                .transition(step_in())
                .child(entry(pal, kit, message, at, step, key))
        })
        .collect()
}

fn pulse(pal: &Pal, key: &str) -> El {
    row().w(MARK).shrink().center().child(cards::beat(pal, key, 8.0))
}

fn still(pal: &Pal) -> El {
    row().w(MARK).shrink().center().child(el().size(8.0, 8.0).radius(4.0).fill(pal.accent))
}

fn flip(id: u64) -> impl Fn(&mut App) + Clone + 'static {
    move |app: &mut App| {
        if let Some(m) = app.chat.messages.iter_mut().find(|m| m.id == id) {
            m.steps_open = !m.steps_open;
        }
    }
}

fn added(pal: &Pal, step: &AgentStep, key: String) -> El {
    col()
        .key(key)
        .label(format!("You said: {}", step.label))
        .w_full()
        .items_end()
        .transition(arrive())
        .child(
            col()
                .max_w(420.0)
                .min_w(0.0)
                .px(14.0)
                .py(9.0)
                .radius(18.0)
                .fill(pal.bubble)
                .child(label(step.label.clone(), 13.5, pal.text).wrap_anywhere().selectable(true)),
        )
}

fn since(message: &Message) -> u64 {
    message.since.as_ref().map_or(0, |(_, start)| Instant::now().duration_since(*start).as_secs())
}

pub(super) struct Told<'a> {
    pub app: &'a App,
    pub pal: &'a Pal,
    pub kit: &'a Kit,
    pub message: &'a Message,
    pub key: &'a str,
    pub plan: Option<(&'a [String], usize)>,
    pub last: bool,
}

impl Told<'_> {
    fn waiting(&self) -> El {
        let Self { pal, message, key, .. } = *self;
        let words = agent::now(&message.steps).map_or(READING, |step| plain(&step.label)).to_string();
        let long = since(message);
        let shown = if long >= 3 { format!("{words}, {long} s") } else { words.clone() };
        let line = row().w_full().gap(8.0).center_y().role("status").label(words.clone()).child(pulse(pal, key)).child(
            label(shown, 14.0, pal.muted).key(format!("{key}-now-{words}")).truncate().min_w(0.0).transition(step_in()),
        );
        let said = message.steps.iter().enumerate().filter(|(_, step)| spoken(step));
        col()
            .key(format!("{key}-wait"))
            .w_full()
            .gap(10.0)
            .child(line)
            .children(self.answers())
            .children(said.map(|(at, step)| added(pal, step, format!("{key}-said{at}"))))
    }

    fn answers(&self) -> Vec<El> {
        let asked = self.message.steps.iter().enumerate().filter(|(_, step)| chosen(step));
        asked.map(|(at, step)| answered(self.app, self.pal, self.kit, self.message, at, step, self.key, self.last)).collect()
    }

    fn said(&self) -> Option<El> {
        let words: Vec<(usize, &AgentStep)> = self.message.steps.iter().enumerate().filter(|(_, step)| spoken(step)).collect();
        if words.is_empty() {
            return None;
        }
        let unread = words.iter().any(|(_, step)| step.status == StepStatus::Running);
        let title = if unread { "You added. Orryn reads this next" } else { "You added" };
        let lines = words.into_iter().map(|(at, step)| {
            label(step.label.clone(), 14.0, self.pal.text)
                .key(format!("{}-said{at}", self.key))
                .w_full()
                .wrap_anywhere()
                .selectable(true)
                .transition(step_in())
        });
        Some(col().w_full().pl(MARK + SPACE).gap(3.0).child(label(title, 12.5, self.pal.muted).role("status")).children(lines))
    }

    fn working(&self) -> El {
        let Self { pal, kit, message, key, .. } = *self;
        let current = agent::now(&message.steps);
        let asks = message.ask.is_some();
        let title = if asks { WAITING } else { current.map_or(READING, |step| plain(&step.label)) }.to_string();
        let place = current.filter(|_| !asks).and_then(|step| step.detail.as_deref()).map(short_place).unwrap_or_default();
        let long = since(message);
        let time = (long > 0 && !asks).then(|| format!("{long} s"));
        let under: Vec<String> = [Some(place).filter(|place| !place.is_empty()), time].into_iter().flatten().collect();
        let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
            strong(title.clone(), 15.0, pal.text).key(format!("{key}-now-{title}")).w_full().wrap_anywhere().transition(step_in()).role("status"),
        );
        if !under.is_empty() {
            words = words.child(label(under.join(", "), 13.0, pal.muted).w_full().truncate());
        }
        let stop = icon_button(pal, format!("{key}-halt"), &icons::STOP_FULL, "Stop").on_press(|app: &mut App, tx: &mut Tx| {
            app.chat.stop();
            app.chat.persist(&app.state);
            app.tap(tx);
        });
        let head = row().w_full().gap(SPACE).center_y().child(if asks { still(pal) } else { pulse(pal, key) }).child(words).child(stop);
        let beside = message.steps.iter().filter(|step| runs(step) && current.is_none_or(|now| !std::ptr::eq(*step, now)));
        let beside: Vec<El> = beside.map(|step| line(pal, step)).collect();
        let done = message.steps.iter().filter(|step| !runs(step) && told(step)).count();
        let plan = self.plan.map(|(steps, done)| col().w_full().pr(8.0).child(cards::planned(pal, steps, done, message.ask.is_none(), key)));
        let mut card = panel(pal)
            .key(format!("{key}-work"))
            .shrink()
            .gap(8.0)
            .pr(8.0)
            .pt(10.0)
            .pb(if done > 0 { 6.0 } else { 12.0 })
            .motion(MOVE)
            .transition(arrive())
            .child(head)
            .children(plan)
            .children((!beside.is_empty()).then(|| col().w_full().pr(8.0).children(beside)))
            .children(self.answers().into_iter().map(|one| col().w_full().pr(8.0).child(one)))
            .children(self.said());
        if done > 0 {
            let open = message.steps_open;
            let words = if done == 1 { "1 step done".to_string() } else { format!("{done} steps done") };
            let count = icon(&icons::CHECK, 15.0).color(pal.success).key(format!("{key}-past-{done}")).transition(swap());
            card = card.child(
                row()
                    .key(format!("{key}-past"))
                    .role("button")
                    .label(words.clone())
                    .focusable(true)
                    .w_full()
                    .min_h(40.0)
                    .pr(14.0)
                    .gap(SPACE)
                    .center_y()
                    .on_press(flip(message.id))
                    .child(row().w(MARK).shrink().center().child(count))
                    .child(label(words, 13.0, pal.muted).grow(1.0))
                    .child(chevron(pal, &format!("{key}-past"), open)),
            );
            if open {
                let past = trail(pal, kit, message, key, true);
                card = card.child(col().key(format!("{key}-trail")).w_full().pr(8.0).pb(6.0).transition(unfold()).children(past));
            }
        }
        card
    }

    fn finished(&self, evidence: Vec<El>) -> Option<El> {
        let Self { pal, kit, message, key, .. } = *self;
        let short = self.plan.filter(|(steps, done)| done < &steps.len()).map(|(steps, done)| format!("{done} of {} planned steps done", steps.len()));
        let words: Vec<String> = [sentence(&message.steps), short].into_iter().flatten().collect();
        let mut words = words.join(". ");
        if words.is_empty() && (self.plan.is_some() || !evidence.is_empty()) {
            words = "Details".into();
        }
        let said = message.steps.iter().enumerate().filter(|(_, step)| spoken(step)).map(|(at, step)| added(pal, step, format!("{key}-said{at}")));
        let above: Vec<El> = said.chain(self.answers()).collect();
        if words.is_empty() {
            return (!above.is_empty()).then(|| col().w_full().gap(8.0).children(above));
        }
        let open = message.steps_open;
        let line = label(words.clone(), 13.0, pal.muted).min_w(0.0).wrap_anywhere();
        let told = if words.chars().count() > LONG { line.grow(1.0) } else { line };
        let above = (!above.is_empty()).then(|| col().w_full().gap(8.0).pb(8.0).children(above));
        let mut block = col().key(format!("{key}-told")).w_full().gap(4.0).children(above).child(
            row()
                .key(format!("{key}-steps"))
                .role("button")
                .label(words.clone())
                .focusable(true)
                .w_full()
                .min_h(32.0)
                .gap(8.0)
                .center_y()
                .on_press(flip(message.id))
                .child(told)
                .child(chevron(pal, &format!("{key}-steps"), open)),
        );
        if open {
            block = block.child(
                col()
                    .key(format!("{key}-trail"))
                    .w_full()
                    .pb(4.0)
                    .gap(2.0)
                    .transition(unfold())
                    .children(self.plan.map(|(steps, done)| cards::planned(pal, steps, done, false, key).pb(6.0)))
                    .children(trail(pal, kit, message, key, false))
                    .children(evidence),
            );
        }
        Some(block)
    }

    pub fn view(&self, evidence: Vec<El>) -> Option<El> {
        let message = self.message;
        match (message.streaming, message.worked() || self.plan.is_some()) {
            (true, true) => Some(self.working()),
            (true, false) if message.body.trim().is_empty() || message.steps.iter().any(|step| spoken(step) || chosen(step)) => Some(self.waiting()),
            (true, false) => None,
            (false, _) => self.finished(evidence),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: StepKind, label: &str, ms: u64) -> AgentStep {
        AgentStep::finished(kind, label, None, true, Some(ms))
    }

    #[test]
    fn finished_work_is_told_in_one_plain_sentence() {
        let lease = step(StepKind::File, "Read lease.pdf", 4_000);
        let web = step(StepKind::Web, "Read 4 of 5 sources", 4_200);
        let day = step(StepKind::Tool, "Read your calendar", 3_800);
        let usb = step(StepKind::Tool, "USB drive opened", 100);
        assert_eq!(sentence(std::slice::from_ref(&lease)).as_deref(), Some("Read lease.pdf in 4 s"));
        assert_eq!(sentence(&[lease.clone(), web.clone(), day.clone()]).as_deref(), Some("Read lease.pdf, read 4 of 5 sources and read your calendar in 12 s"));
        assert_eq!(sentence(&[lease.clone(), lease.clone(), usb]).as_deref(), Some("Read lease.pdf and USB drive opened in 8.1 s"));
        let five = [lease.clone(), web, day, step(StepKind::Tool, "Opened Mail", 0), step(StepKind::Tool, "Saved a note", 0)];
        assert_eq!(sentence(&five).as_deref(), Some("Read lease.pdf, read 4 of 5 sources, read your calendar and 2 more in 12 s"));
    }

    #[test]
    fn failures_are_named_and_model_steps_are_not() {
        let model = step(StepKind::Model, "Model ready", 400);
        let broken = AgentStep::finished(StepKind::Tool, "Opened Mail", None, false, Some(50));
        assert_eq!(sentence(std::slice::from_ref(&model)), None);
        assert_eq!(sentence(std::slice::from_ref(&broken)).as_deref(), Some("1 step did not work"));
        let read = step(StepKind::File, "Read lease.pdf", 2_000);
        assert_eq!(sentence(&[read, broken.clone(), broken]).as_deref(), Some("Read lease.pdf in 2.1 s. 2 steps did not work"));
    }

    #[test]
    fn the_step_on_top_is_the_one_that_runs_now() {
        let done = step(StepKind::File, "Read lease.pdf", 10);
        let helper = AgentStep::running(StepKind::Helper, "Asking a helper…", None);
        let mut inner = AgentStep::running(StepKind::Web, "Reading sources…", None);
        inner.inner = true;
        let said = AgentStep::running(StepKind::Said, "And by Friday", None);
        let all = [done.clone(), helper, inner, said];
        assert_eq!(agent::now(&all).map(|step| step.label.as_str()), Some("Asking a helper…"));
        assert_eq!(agent::now(&[done]).map(|step| step.label.as_str()), Some("Read lease.pdf"));
        assert!(agent::now(&[]).is_none());
    }
}
