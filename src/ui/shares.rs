use rune::{El, TextEdit, Tx, col, icon, row};
use rune_kit::Kit;

use super::settings::fetch::{Fetch, Got};
use super::settings::rows::{group, tile};
use super::settings::{Draft, Page};
use super::theme::{Kind as Look, Pal, button, entry, field, find, finder, icon_button, label};
use super::{App, Sheet, icons};
use crate::mcp::shares::{self, Field, Kind, Share, Taken, Values};
use crate::mcp::{LOCAL, Server, Way};
use crate::routines::{Routine, Start, Watch};
use crate::state::OrrynState;

const SHOWN: usize = 60;
const PAPER: &str = "### File: ";

#[derive(Default)]
pub struct Shares {
    find: TextEdit,
    form: Option<Form>,
    got: Fetch<Taken>,
}

struct Form {
    server: String,
    share: Share,
    typed: Vec<TextEdit>,
    watch: bool,
}

pub type Offer = (String, String, Share);

impl Form {
    fn values(&self) -> Values {
        self.share.fields.iter().zip(&self.typed).map(|(field, typed)| (field.name.clone(), typed.text.trim().to_string())).collect()
    }
}

fn usable(server: &&Server) -> bool {
    server.on && (LOCAL || matches!(server.way, Way::Link { .. }))
}

pub fn offered(state: &OrrynState, kind: Option<Kind>) -> Vec<Offer> {
    let of = |server: &Server| -> Vec<Offer> {
        let wanted = server.shares.iter().filter(|share| kind.is_none_or(|kind| share.kind == kind));
        wanted.map(|share| (server.id.clone(), server.name.clone(), share.clone())).collect()
    };
    state.servers.iter().filter(usable).flat_map(of).collect()
}

fn many(count: usize, one: &str) -> Option<String> {
    match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        count => Some(format!("{count} {one}s")),
    }
}

pub fn counted(shares: &[Share]) -> Option<String> {
    let of = |kind: Kind| shares.iter().filter(|share| share.kind == kind).count();
    let parts = [many(of(Kind::Prompt), "prompt"), many(of(Kind::File), "file")];
    Some(parts.into_iter().flatten().collect::<Vec<_>>().join(", ")).filter(|words| !words.is_empty())
}

pub fn glyph(kind: Kind) -> &'static rune::Icon {
    match kind {
        Kind::Prompt => &icons::SPARK,
        Kind::File => &icons::FILE,
    }
}

fn joined(before: Option<(String, String)>, name: String, text: String) -> (String, String) {
    match before {
        Some((had, words)) if had != name => {
            let first = if words.starts_with(PAPER) { words } else { format!("{PAPER}{had}\n\n{words}") };
            (format!("{had}, {name}"), format!("{first}\n\n{PAPER}{name}\n\n{text}"))
        }
        _ => (name, text),
    }
}

fn form(app: &mut App, at: usize) -> &mut TextEdit {
    let form = app.shares.form.get_or_insert_with(|| Form { server: String::new(), share: Share::default(), typed: Vec::new(), watch: false });
    if form.typed.len() <= at {
        form.typed.resize_with(at + 1, TextEdit::default);
    }
    &mut form.typed[at]
}

impl App {
    pub fn open_shares(&mut self, tx: &mut Tx) {
        self.shares.find.clear();
        self.sheet = Some(Sheet::Shares);
        self.tap(tx);
    }

    pub fn take_share(&mut self, server: String, share: Share, tx: &mut Tx) {
        if share.fields.is_empty() {
            return self.fetch_share(server, share, Values::default(), tx);
        }
        self.fill_share(server, share, false, tx);
    }

    fn fill_share(&mut self, server: String, share: Share, watch: bool, tx: &mut Tx) {
        let typed = share.fields.iter().map(|_| TextEdit::default()).collect();
        self.shares.form = Some(Form { server, share, typed, watch });
        self.sheet = Some(Sheet::Share);
        tx.focus("share-0", false);
    }

    fn fetch_share(&mut self, server: String, share: Share, values: Values, tx: &mut Tx) {
        self.sheet = None;
        self.shares.form = None;
        self.say(format!("Reading {}…", share.title), tx);
        let (state, wake) = (self.state.clone(), self.wake());
        self.shares.got.start(wake, move || shares::take(&server, &share, &values, &state));
        tx.request_poll();
    }

    fn send_share(&mut self, tx: &mut Tx) {
        let Some(form) = &self.shares.form else {
            return;
        };
        let values = form.values();
        if let Some(field) = form.share.missing(&values) {
            let at = form.share.fields.iter().position(|known| known == field).unwrap_or_default();
            let words = format!("Fill in {}", field.shown().to_lowercase());
            tx.focus(format!("share-{at}"), false);
            return self.say(words, tx);
        }
        let (server, share, watch) = (form.server.clone(), form.share.clone(), form.watch);
        if watch { self.watch_share(&server, &share, &values, tx) } else { self.fetch_share(server, share, values, tx) }
    }

    fn watch_share(&mut self, server: &str, share: &Share, values: &Values, tx: &mut Tx) {
        let Some(service) = self.state.read().server(server).map(|server| server.name.clone()) else {
            return;
        };
        let watch = Watch::Service { server: server.into(), service, uri: share.place(values), title: share.title.clone() };
        self.sheet = None;
        self.shares.form = None;
        self.open_setting(Page::Routines, tx);
        self.draft = Some(Draft::new(&Routine { start: Start::Change(watch), ..Routine::new(&share.title, "", Start::Time) }));
    }

    pub(super) fn attach_paper(&mut self, name: String, text: String, tx: &mut Tx) {
        let (name, text) = joined(self.chat.attachment.take(), name, text);
        self.attach_text(name, text, tx);
    }

    pub(super) fn share_arrived(&mut self, tx: &mut Tx) -> bool {
        if !self.shares.got.changed() {
            return false;
        }
        let got = std::mem::take(&mut *self.shares.got.now());
        match got {
            Got::Here(taken) => {
                self.toast = None;
                let Taken { words, papers, pictures } = taken;
                if !words.is_empty() {
                    let before = self.composer.text.trim_end().to_string();
                    let end = self.composer.text.len();
                    self.composer.set_selection(if before.is_empty() { 0 } else { before.len() }, end);
                    self.composer.insert(&if before.is_empty() { words } else { format!("\n\n{words}") });
                }
                papers.into_iter().for_each(|(name, text)| self.attach_paper(name, text, tx));
                pictures.into_iter().for_each(|(name, bytes)| self.attach_photo(name, bytes, tx));
                self.go(super::Tab::Chat, tx);
                tx.focus("composer", false);
            }
            Got::Problem(problem) => self.say(problem, tx),
            Got::Nothing | Got::Busy => return false,
        }
        true
    }
}

fn line(pal: &Pal, at: usize, (server, _, share): &Offer) -> El {
    let (id, taken) = (server.clone(), share.clone());
    let about = if share.about.is_empty() { share.key.clone() } else { share.about.clone() };
    let mut line = row()
        .key(format!("share-row-{at}"))
        .w_full()
        .min_h(60.0)
        .pl(16.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .hover(pal.raised.alpha(0.5))
        .child(
            row()
                .key(format!("share-take-{at}"))
                .role("button")
                .label(format!("Use {}", share.title))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .py(10.0)
                .gap(12.0)
                .center_y()
                .on_press(move |app: &mut App, tx: &mut Tx| app.take_share(id.clone(), taken.clone(), tx))
                .child(tile(pal, glyph(share.kind), 34.0, pal.accent))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(label(share.title.clone(), 14.0, pal.text).w_full().truncate())
                        .child(label(about, 12.5, pal.muted).w_full().wrap().max_lines(2)),
                ),
        );
    if share.kind == Kind::File {
        let (id, watched) = (server.clone(), share.clone());
        line = line.child(icon_button(pal, format!("share-watch-{at}"), &icons::BELL, "Tell me when it changes").on_press(
            move |app: &mut App, tx: &mut Tx| {
                if watched.fields.is_empty() {
                    app.watch_share(&id, &watched, &Values::default(), tx);
                } else {
                    app.fill_share(id.clone(), watched.clone(), true, tx);
                }
            },
        ));
    }
    line
}

pub fn view(app: &App, pal: &Pal, kit: &Kit) -> El {
    let edit = &app.shares.find;
    let wanted = edit.text.trim().to_lowercase();
    let all = offered(&app.state.read(), None);
    let fits = |(_, service, share): &Offer| {
        [&share.title, &share.about, &share.key, service].iter().any(|text| text.to_lowercase().contains(&wanted))
    };
    let mut found: Vec<Offer> = all.into_iter().filter(fits).collect();
    let more = found.len() > SHOWN;
    found.truncate(SHOWN);
    let input = finder(edit, "Find a prompt or a file").on_edit(|app: &mut App| &mut app.shares.find).build(kit).key("share-find");
    let mut page = col()
        .w_full()
        .gap(16.0)
        .child(label("Prompts and files that your services offer. You see a prompt before it is sent.", 13.0, pal.muted).w_full().wrap())
        .child(find(pal, edit, input).w_full());
    if found.is_empty() {
        return page.child(label("Nothing like that here.", 13.5, pal.muted).w_full().wrap());
    }
    let mut at = 0;
    while at < found.len() {
        let server = found[at].0.clone();
        let own = found[at..].iter().take_while(|one| one.0 == server).count();
        page = page.child(group(pal, &found[at].1, "", (at..at + own).map(|at| line(pal, at, &found[at]))));
        at += own;
    }
    page.children(more.then(|| label("Write more of the name to see the rest.", 12.5, pal.muted).w_full().wrap()))
}

fn asked(pal: &Pal, kit: &Kit, at: usize, one: &Field, typed: &TextEdit) -> El {
    let title = if one.needed { one.shown() } else { format!("{}, if you want", one.shown()) };
    let hint = if one.about.is_empty() { one.shown() } else { one.about.clone() };
    let input = entry(typed, &hint)
        .on_edit(move |app: &mut App| form(app, at))
        .on_submit(|app: &mut App, tx: &mut Tx| app.send_share(tx))
        .build(kit)
        .key(format!("share-{at}"));
    col().w_full().gap(6.0).child(label(title, 12.5, pal.muted).w_full().wrap()).child(field(pal, typed, input).w_full())
}

pub fn title(app: &App) -> String {
    app.shares.form.as_ref().map(|form| form.share.title.clone()).unwrap_or_default()
}

pub fn fields(app: &App, pal: &Pal, kit: &Kit) -> El {
    let Some(form) = &app.shares.form else {
        return col();
    };
    let word = match (form.watch, form.share.kind) {
        (true, _) => "Go on",
        (_, Kind::Prompt) => "Put it in the chat",
        (_, Kind::File) => "Add the file",
    };
    let mut page = col().w_full().gap(14.0);
    if !form.share.about.is_empty() {
        page = page.child(
            row()
                .w_full()
                .gap(10.0)
                .child(icon(glyph(form.share.kind), 17.0).color(pal.accent).shrink())
                .child(label(form.share.about.clone(), 13.5, pal.secondary).grow(1.0).min_w(0.0).wrap()),
        );
    }
    page.children(form.share.fields.iter().zip(&form.typed).enumerate().map(|(at, (one, typed))| asked(pal, kit, at, one, typed)))
        .child(row().w_full().child(button(pal, "share-go", word, Look::Primary).on_press(|app: &mut App, tx: &mut Tx| app.send_share(tx))))
}

pub fn sample(app: &mut App, server: &str, key: &str) {
    let share = app.state.read().server(server).and_then(|server| server.shares.iter().find(|share| share.key == key).cloned());
    if let Some(share) = share {
        let typed = share.fields.iter().map(|_| TextEdit::default()).collect();
        app.shares.form = Some(Form { server: server.into(), share, typed, watch: false });
        app.sheet = Some(Sheet::Share);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_file_joins_the_first_and_the_same_one_is_replaced() {
        let one = joined(None, "a.md".into(), "A".into());
        assert_eq!(one, ("a.md".to_string(), "A".to_string()));
        assert_eq!(joined(Some(one.clone()), "a.md".into(), "A2".into()).1, "A2");
        let two = joined(Some(one), "b.md".into(), "B".into());
        assert_eq!(two.0, "a.md, b.md");
        assert_eq!(two.1, "### File: a.md\n\nA\n\n### File: b.md\n\nB");
        let three = joined(Some(two), "c.md".into(), "C".into());
        assert_eq!(three.1.matches(PAPER).count(), 3);
    }

    #[test]
    fn what_a_service_offers_is_counted_in_plain_words() {
        let share = |kind| Share { kind, ..Share::default() };
        assert_eq!(counted(&[]), None);
        assert_eq!(counted(&[share(Kind::Prompt), share(Kind::File), share(Kind::File)]).unwrap(), "1 prompt, 2 files");
    }
}
