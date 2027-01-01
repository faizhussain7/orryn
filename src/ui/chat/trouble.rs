use rune::{El, Tx, col, row};

use super::super::motion::arrive;
use super::super::settings::Page;
use super::super::theme::{Kind, Pal, button, label, panel, strong};
use super::super::{App, Sheet, downloaded};
use crate::chat::{Host, trouble};
use crate::models::ModelId;

const SAFE: &str = "Your question is safe.";

fn parts(why: &str) -> (String, String) {
    let why = why.trim();
    let end = why.char_indices().find(|(at, letter)| {
        matches!(letter, '.' | '!' | '?' | '。' | '।') && why[at + letter.len_utf8()..].chars().next().is_none_or(char::is_whitespace)
    });
    let (lead, rest) = match end {
        Some((at, letter)) => why.split_at(at + letter.len_utf8()),
        None => (why, ""),
    };
    let lead = lead.trim_end_matches('.').trim();
    (if lead.is_empty() { "No answer came back".into() } else { lead.to_string() }, rest.trim().to_string())
}

impl App {
    fn ask_with(&mut self, id: ModelId, tx: &mut Tx) {
        self.select_model(id, tx);
        self.ask_again(tx);
    }

    fn next_free(&self) -> Option<(ModelId, String)> {
        let state = self.state.read();
        let now = state.settings.active_model.clone();
        let picks = state.cloud_picks();
        let at = picks.iter().position(|one| Some(&one.id) == now.as_ref()).map_or(0, |at| at + 1);
        let (before, after) = picks.split_at(at.min(picks.len()));
        let free = |id: &ModelId| state.cloud(id).is_some_and(|(account, offer)| offer.free && !account.mine());
        let next = after.iter().chain(before).find(|one| Some(&one.id) != now.as_ref() && free(&one.id))?;
        Some((next.id.clone(), next.name.clone()))
    }
}

pub(super) fn view(app: &App, pal: &Pal, body: &str, key: &str, last: bool) -> Option<El> {
    let (host, why) = trouble(body)?;
    let (lead, rest) = parts(why);
    let more = if last { format!("{rest} {SAFE}").trim().to_string() } else { rest };
    let card = panel(pal)
        .key(format!("{key}-trouble"))
        .shrink()
        .gap(6.0)
        .transition(arrive())
        .child(strong(lead, 16.0, pal.text).w_full().wrap_anywhere().selectable(true))
        .children((!more.is_empty()).then(|| label(more, 14.0, pal.muted).w_full().wrap_anywhere().selectable(true)));
    if !last || app.chat.pending() {
        return Some(card);
    }
    let wide = |name: &str, words: String, look: Kind| button(pal, format!("{key}-{name}"), words, look).h(44.0).radius(22.0).px(18.0);
    let mut ways = Vec::new();
    if host == Host::Cloud && let Some((id, name)) = app.next_free() {
        ways.push(wide("next", format!("Ask {name}"), Kind::Primary).on_press(move |app: &mut App, tx: &mut Tx| app.ask_with(id.clone(), tx)));
    }
    if host != Host::Device && let Some(own) = downloaded(app).into_iter().next() {
        let look = if ways.is_empty() { Kind::Primary } else { Kind::Secondary };
        ways.push(wide("here", "Use this device".into(), look).on_press(move |app: &mut App, tx: &mut Tx| app.ask_with(own.id.clone(), tx)));
    }
    let look = if ways.is_empty() { Kind::Primary } else { Kind::Secondary };
    ways.push(wide("again", "Try again".into(), look).on_press(|app: &mut App, tx: &mut Tx| app.ask_again(tx)));
    ways.push(match host {
        Host::Device => wide("other", "Choose another model".into(), Kind::Ghost).on_press(|app: &mut App| app.sheet = Some(Sheet::Switcher)),
        Host::Cloud => wide("clouds", "Cloud settings".into(), Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Cloud, tx)),
        Host::Lent => wide("devices", "Your devices".into(), Kind::Ghost).on_press(|app: &mut App, tx: &mut Tx| app.open_setting(Page::Devices, tx)),
    });
    Some(card.child(row().w_full().pt(8.0).gap(8.0).flex_wrap().children(ways.into_iter().map(|way| col().shrink().child(way)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_sentence_leads_and_the_rest_explains() {
        let cut = |why: &str| -> (String, String) { parts(why) };
        let two = |lead: &str, rest: &str| (lead.to_string(), rest.to_string());
        assert_eq!(cut("OpenRouter does not offer this model any more. Choose another one"), two("OpenRouter does not offer this model any more", "Choose another one"));
        assert_eq!(cut("The limit of Groq is reached"), two("The limit of Groq is reached", ""));
        assert_eq!(cut("api.example.com has a problem right now. Try again in 1.5 minutes."), two("api.example.com has a problem right now", "Try again in 1.5 minutes."));
        assert_eq!(cut("  "), two("No answer came back", ""));
    }
}
