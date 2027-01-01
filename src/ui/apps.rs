use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rune::{El, Tx, col, icon, row};
use serde_json::{Value, json};

use super::pages::{HEIGHT, INLINE, START_HEIGHT, frame};
use super::theme::{Kind, Pal, button, icon_button, label, pill, strong};
use super::{App, MOBILE, icons};
use crate::access::Access;
use crate::chat::Message;
use crate::genui::UiBlock;
use crate::mcp::view::{self, Got, REFUSED, Said, Shown};
use crate::mcp::{self, Rule, Server};

const BAR: f32 = 52.0;
const ASK: f32 = 104.0;
const CALLS: u32 = 300;
const ASKS: usize = 6;
const NOES: u8 = 2;

static ASKED: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq)]
enum Wish {
    Visit(String),
    Say(String),
    Tool { name: String, title: String, input: Value, reads: bool },
}

#[derive(Debug, Clone, PartialEq)]
struct Ask {
    number: u64,
    id: Value,
    wish: Wish,
}

impl Ask {
    fn title(&self, service: &str) -> String {
        match &self.wish {
            Wish::Visit(_) => format!("{service} wants to open a link"),
            Wish::Say(_) => format!("{service} wants to send this as your message"),
            Wish::Tool { title, .. } => format!("{service} wants to use “{title}”"),
        }
    }

    fn words(&self) -> String {
        match &self.wish {
            Wish::Visit(url) => url.clone(),
            Wish::Say(text) => text.clone(),
            Wish::Tool { input, .. } => {
                let one = |(name, value): (&String, &Value)| {
                    let name = name.replace(['_', '-'], " ");
                    let mut letters = name.chars();
                    let first: String = letters.next().into_iter().flat_map(char::to_uppercase).collect();
                    let value = value.as_str().map_or_else(|| value.to_string(), str::to_string);
                    format!("{first}{}: {value}", letters.as_str())
                };
                input.as_object().into_iter().flatten().map(one).collect::<Vec<_>>().join(", ")
            }
        }
    }

    fn accept(&self) -> &'static str {
        match &self.wish {
            Wish::Visit(_) => "Open",
            Wish::Say(_) => "Send",
            Wish::Tool { .. } => "Allow",
        }
    }

    fn lasting(&self) -> bool {
        matches!(self.wish, Wish::Tool { .. })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Reply {
    No,
    Once,
    Always,
}

#[derive(Default)]
pub struct Desk {
    asks: VecDeque<Ask>,
    told: u64,
    calls: u32,
    free: HashSet<String>,
    noes: HashMap<String, u8>,
    note: String,
    greeted: bool,
    stop: Arc<AtomicBool>,
}

impl Desk {
    pub(super) fn sample(name: &str, title: &str, input: Value) -> Self {
        let mut desk = Self::default();
        let wish = Wish::Tool { name: name.into(), title: title.into(), input, reads: false };
        desk.asks.push_back(Ask { number: 0, id: Value::Null, wish });
        desk
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn key(session: &str, message: u64, index: usize) -> String {
    format!("app-{session}-{message}-{index}")
}

pub fn is(key: &str) -> bool {
    key.starts_with("app-")
}

pub fn shown(message: &Message) -> impl Iterator<Item = &Shown> {
    message.blocks.iter().filter_map(|block| match block {
        UiBlock::App(shown) => Some(&**shown),
        _ => None,
    })
}

#[derive(Debug, PartialEq)]
enum Way {
    Go,
    Ask(String, bool),
    No(&'static str),
}

fn way(server: &Server, desk: Option<&Desk>, name: &str, access: Access) -> Way {
    if !server.on {
        return Way::No("The service is turned off");
    }
    let Some(tool) = server.tools.iter().find(|tool| tool.name == name && !tool.not_for_pages) else {
        return Way::No("This tool is not available to pages");
    };
    match server.rule(name) {
        Rule::Off => Way::No("The user turned this tool off"),
        _ if desk.is_some_and(|desk| desk.calls >= CALLS) => Way::No("This page has used all its tool calls"),
        Rule::Allow => Way::Go,
        Rule::Ask if access == Access::Full => Way::Go,
        Rule::Ask if desk.is_some_and(|desk| desk.free.contains(name)) => Way::Go,
        Rule::Ask if desk.is_some_and(|desk| desk.noes.get(name).is_some_and(|noes| *noes >= NOES)) => {
            Way::No("The user did not allow this")
        }
        Rule::Ask => Way::Ask(tool.shown(), tool.reads),
    }
}

impl App {
    fn app_shown(&self, wanted: &str) -> Option<Shown> {
        self.chat.messages.iter().find_map(|message| {
            message.blocks.iter().enumerate().find_map(|(index, block)| match block {
                UiBlock::App(shown) if key(&self.chat.session_id, message.id, index) == wanted => Some((**shown).clone()),
                _ => None,
            })
        })
    }

    fn app_tell(&self, key: &str, message: &Value) {
        let script = view::script(message);
        match self.pages.find(key) {
            Some(page) => page.run(&script),
            None => crate::platform::pages::reply(&script),
        }
    }

    fn app_way(&self, key: &str, shown: &Shown, name: &str) -> Way {
        let state = self.state.read();
        match state.server(&shown.server) {
            Some(server) => way(server, self.pages.desks.get(key), name, state.settings.access),
            None => Way::No("The service is not here any more"),
        }
    }

    pub(super) fn app_said(&mut self, key: &str, said: &str, tx: &mut Tx) -> bool {
        let Some(shown) = self.app_shown(key) else {
            return false;
        };
        match view::hear(said) {
            Said::Nothing => return false,
            Said::Answer(answer) => {
                self.app_tell(key, &answer);
                return false;
            }
            Said::Hello(id) => {
                let reach = view::ready(&shown.server, &shown.uri).map(|view| view.reach.clone()).unwrap_or_default();
                let look = match self.pages.find(key) {
                    Some(page) => page.look(self.pages.full.as_deref() == Some(key)),
                    None => view::Look { dark: self.dark(), full: true, width: 0.0, tallest: 0.0, phone: true },
                };
                let welcome = {
                    let state = self.state.read();
                    let tools = state.server(&shown.server).into_iter().flat_map(|server| &server.tools);
                    look.welcome(&id, tools.into_iter().find(|tool| tool.name == shown.tool), &reach)
                };
                let mut desk = Desk::default();
                desk.greeted = true;
                self.pages.desks.insert(key.to_string(), desk);
                self.app_tell(key, &welcome);
            }
            Said::Begin => {
                let first = self.pages.desks.get_mut(key).is_some_and(|desk| std::mem::take(&mut desk.greeted));
                for message in view::story(&shown).iter().filter(|_| first) {
                    self.app_tell(key, message);
                }
                return false;
            }
            Said::Height(height) => return self.pages.grow(key, height),
            Said::Mode { id, full } => {
                if INLINE {
                    self.pages.full = full.then(|| key.to_string());
                    tx.request_poll();
                }
                let mode = if full || !INLINE { "fullscreen" } else { "inline" };
                self.app_tell(key, &view::reply(&id, json!({ "mode": mode })));
            }
            Said::Note { id, text } => {
                self.pages.desks.entry(key.to_string()).or_default().note = text;
                self.app_tell(key, &view::reply(&id, json!({})));
            }
            Said::Read { id, uri } => {
                let (state, server) = (self.state.clone(), shown.server);
                self.app_work(key, id, move |_| view::read(&server, &uri, &state));
            }
            Said::Visit { id, url } => self.app_ask(key, id, Wish::Visit(url)),
            Said::Say { id, text } => self.app_ask(key, id, Wish::Say(text)),
            Said::Tool { id, name, input } => match self.app_way(key, &shown, &name) {
                Way::Go => self.app_call(key, id, &shown.server, name, input),
                Way::Ask(title, reads) => self.app_ask(key, id, Wish::Tool { name, title, input, reads }),
                Way::No(why) => self.app_tell(key, &view::refuse(&id, REFUSED, why)),
            },
        }
        true
    }

    fn app_ask(&mut self, key: &str, id: Value, wish: Wish) {
        let desk = self.pages.desks.entry(key.to_string()).or_default();
        if desk.asks.len() >= ASKS {
            self.app_tell(key, &view::refuse(&id, REFUSED, "Too many questions are waiting for the user"));
            return;
        }
        desk.asks.push_back(Ask { number: ASKED.fetch_add(1, Ordering::Relaxed), id, wish });
    }

    fn app_work(&mut self, key: &str, id: Value, work: impl FnOnce(&AtomicBool) -> Result<Value, String> + Send + 'static) {
        let desk = self.pages.desks.entry(key.to_string()).or_default();
        desk.calls += 1;
        let (key, stop, replies, wake) = (key.to_string(), desk.stop.clone(), self.pages.replies.clone(), self.wake());
        std::thread::spawn(move || {
            let answer = work(&stop).map_or_else(|why| view::refuse(&id, REFUSED, &why), |result| view::reply(&id, result));
            if !stop.load(Ordering::Relaxed) {
                replies.lock().push((key, view::script(&answer)));
                wake();
            }
        });
    }

    fn app_call(&mut self, key: &str, id: Value, server: &str, name: String, input: Value) {
        let (state, server) = (self.state.clone(), server.to_string());
        self.app_work(key, id, move |stop| mcp::call(&server, &name, &input, &state, stop));
    }

    fn app_answer(&mut self, key: &str, number: u64, reply: Reply, tx: &mut Tx) {
        let pending = self.chat.pending();
        let Some(shown) = self.app_shown(key) else {
            return;
        };
        let Some(desk) = self.pages.desks.get_mut(key).filter(|desk| desk.asks.front().is_some_and(|ask| ask.number == number)) else {
            return;
        };
        if pending && reply != Reply::No && matches!(desk.asks[0].wish, Wish::Say(_)) {
            desk.told = 0;
            return self.say("Wait for this reply to finish", tx);
        }
        let Some(ask) = desk.asks.pop_front() else {
            return;
        };
        if reply == Reply::No {
            if let Wish::Tool { name, .. } = &ask.wish {
                *desk.noes.entry(name.clone()).or_default() += 1;
            }
            self.app_tell(key, &view::refuse(&ask.id, REFUSED, "The user did not allow this"));
            return self.tap(tx);
        }
        match ask.wish {
            Wish::Visit(url) => {
                crate::support::visit(&url);
                self.app_tell(key, &view::reply(&ask.id, json!({})));
            }
            Wish::Say(text) => {
                self.app_tell(key, &view::reply(&ask.id, json!({})));
                self.pages.full = None;
                crate::platform::pages::close();
                self.send(text, tx);
            }
            Wish::Tool { name, input, reads, .. } => {
                if reads {
                    desk.free.insert(name.clone());
                }
                if reply == Reply::Always {
                    self.state.write().change_server(&shown.server, |server| server.set_rule(&name, Rule::Allow));
                }
                self.app_call(key, ask.id, &shown.server, name, input);
            }
        }
        self.tap(tx);
    }

    pub(super) fn app_questions(&mut self, tx: &mut Tx) -> bool {
        let answers = crate::platform::pages::answers();
        let changed = !answers.is_empty();
        let Some(key) = self.pages.showing.clone().filter(|key| is(key)) else {
            return changed;
        };
        for (number, reply) in answers {
            let reply = match reply {
                1 => Reply::Once,
                2 => Reply::Always,
                _ => Reply::No,
            };
            self.app_answer(&key, number, reply, tx);
        }
        let service = self.app_shown(&key).map(|shown| shown.service).unwrap_or_default();
        if let Some(desk) = self.pages.desks.get_mut(&key)
            && let Some(ask) = desk.asks.front().filter(|ask| ask.number != desk.told)
        {
            crate::platform::pages::ask(ask.number, &ask.title(&service), &ask.words(), ask.accept(), ask.lasting());
            desk.told = ask.number;
        }
        changed
    }

    pub(super) fn app_note(&self) -> Option<(String, String)> {
        self.chat.messages.iter().rev().find_map(|message| {
            message.blocks.iter().enumerate().find_map(|(index, block)| {
                let UiBlock::App(shown) = block else {
                    return None;
                };
                let desk = self.pages.desks.get(&key(&self.chat.session_id, message.id, index))?;
                (!desk.note.is_empty()).then(|| (format!("{}: {}", shown.service, shown.title), desk.note.clone()))
            })
        })
    }

    pub(super) fn app_open(&mut self, key: &str, tx: &mut Tx) {
        let Some(shown) = self.app_shown(key) else {
            return;
        };
        let Some(view) = view::ready(&shown.server, &shown.uri) else {
            view::fetch(&shown.server, &shown.uri, &self.state);
            self.pages.awaiting = Some(key.to_string());
            return self.tap(tx);
        };
        self.pages.awaiting = None;
        if INLINE {
            return self.keep_open(key, tx);
        }
        let (dark, online) = (self.dark(), !view.reach.hosts().is_empty());
        let document = view.document(&shown.title, dark, true);
        if crate::platform::pages::open(key, &shown.title, &document, &view.reach.policy(), online, dark, self.wake()) {
            self.pages.showing = Some(key.to_string());
            self.tap(tx);
        } else {
            self.say("This page could not be opened", tx);
        }
    }

    pub(super) fn app_arrived(&mut self, tx: &mut Tx) {
        let Some(key) = self.pages.awaiting.clone() else {
            return;
        };
        match self.app_shown(&key).map(|shown| view::now(&shown.server, &shown.uri)) {
            Some(Some(Got::Here(_))) => self.app_open(&key, tx),
            Some(Some(Got::Busy)) => {}
            _ => self.pages.awaiting = None,
        }
    }
}

fn question(pal: &Pal, key: &str, shown: &Shown, ask: &Ask) -> El {
    let answer = |name: &str, title: &'static str, kind: Kind, reply: Reply| {
        let (at, number) = (key.to_string(), ask.number);
        button(pal, format!("{key}-{name}"), title, kind)
            .h(34.0)
            .px(14.0)
            .on_press(move |app: &mut App, tx: &mut Tx| app.app_answer(&at, number, reply, tx))
    };
    row()
        .key(format!("{key}-ask"))
        .role("alert")
        .w_full()
        .shrink()
        .px(14.0)
        .py(10.0)
        .gap(12.0)
        .flex_wrap()
        .center_y()
        .fill(pal.accent_soft)
        .child(
            col()
                .grow(1.0)
                .min_w(180.0)
                .gap(3.0)
                .child(strong(ask.title(&shown.service), 13.0, pal.text).w_full().wrap())
                .child(label(ask.words(), 12.5, pal.secondary).w_full().max_lines(3)),
        )
        .child(
            row()
                .gap(6.0)
                .center_y()
                .shrink()
                .child(answer("no", "Not now", Kind::Ghost, Reply::No))
                .children(ask.lasting().then(|| answer("always", "Always", Kind::Secondary, Reply::Always)))
                .child(answer("yes", ask.accept(), Kind::Primary, Reply::Once)),
        )
}

pub fn bar(app: &App, pal: &Pal, key: &str) -> Option<(El, f32)> {
    let shown = app.app_shown(key).filter(|_| is(key))?;
    let ask = app.pages.desks.get(key).and_then(|desk| desk.asks.front());
    let head = row()
        .key("app-bar")
        .w_full()
        .h(BAR)
        .shrink()
        .pl(18.0)
        .pr(8.0)
        .gap(10.0)
        .center_y()
        .child(icon(&icons::PLUG, 16.0).color(pal.accent).shrink())
        .child(strong(shown.title.clone(), 14.0, pal.text).truncate().min_w(0.0))
        .child(label(shown.service.clone(), 12.5, pal.muted).truncate().grow(1.0).min_w(0.0))
        .child(icon_button(pal, "app-bar-close", &icons::CLOSE, "Close full screen").on_press(|app: &mut App, tx: &mut Tx| {
            app.pages.full = None;
            tx.request_poll();
        }));
    let tall = BAR + if ask.is_some() { ASK } else { 0.0 };
    let bar = col().w_full().h(tall).shrink().child(head).children(ask.map(|ask| question(pal, key, &shown, ask).h(ASK)));
    Some((bar, tall))
}

pub fn view(app: &App, pal: &Pal, message: &Message, index: usize, shown: &Shown, width: f32) -> Option<El> {
    if !INLINE && !MOBILE {
        return None;
    }
    let key = key(&app.chat.session_id, message.id, index);
    let live = app.pages.find(&key);
    let failed = live.is_some_and(|page| page.failed());
    let got = view::now(&shown.server, &shown.uri);
    let mut head = row()
        .w_full()
        .min_h(46.0)
        .pl(14.0)
        .pr(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .shrink()
        .child(icon(&icons::PLUG, 15.0).color(pal.accent).shrink())
        .child(strong(shown.title.clone(), 13.0, pal.text).truncate().min_w(0.0))
        .child(label(shown.service.clone(), 12.0, pal.muted).truncate().grow(1.0).min_w(0.0));
    let at = key.clone();
    if live.is_some() && !failed {
        head = head.child(pill(pal, format!("{key}-full"), "Full screen", false).on_press(move |app: &mut App, tx: &mut Tx| {
            app.pages.full = Some(at.clone());
            tx.request_poll();
        }));
    } else if matches!(got, Some(Got::Busy)) {
        head = head.child(label("Loading", 12.5, pal.muted).px(8.0).shrink().role("status"));
    } else if !failed {
        let title = if MOBILE { "Open" } else { "Show" };
        head = head.child(
            pill(pal, format!("{key}-show"), title, true).on_press(move |app: &mut App, tx: &mut Tx| app.app_open(&at, tx)),
        );
    }
    let mut card = col()
        .key(key.clone())
        .w_full()
        .shrink()
        .radius(18.0)
        .clip_rounded(18.0)
        .fill(pal.card)
        .border(1.0, pal.border)
        .child(head);
    if let Some(page) = live.filter(|_| !failed) {
        card = card.child(if app.pages.full.as_deref() == Some(key.as_str()) {
            col().w_full().h(START_HEIGHT.min(page.height)).center().child(label("Showing full screen", 13.0, pal.muted))
        } else {
            frame(app, page, &shown.title, width, page.height.min(HEIGHT), false)
        });
    }
    if INLINE && let Some(ask) = app.pages.desks.get(&key).and_then(|desk| desk.asks.front()) {
        card = card.child(question(pal, &key, shown, ask));
    }
    let foot = match &got {
        _ if failed => Some("This computer could not start its web view".to_string()),
        Some(Got::Problem(problem)) => Some(problem.clone()),
        Some(Got::Here(view)) => {
            let hosts = view.reach.hosts();
            (!hosts.is_empty()).then(|| format!("This page can reach {}", hosts.join(", ")))
        }
        _ => None,
    };
    Some(card.children(foot.map(|foot| label(foot, 12.0, pal.muted).w_full().max_lines(2).px(14.0).pb(12.0))))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::mcp::{Tool, Way as Road};

    fn shop() -> Server {
        let tool = |name: &str, reads, not_for_pages| Tool { name: name.into(), reads, not_for_pages, ..Tool::default() };
        let mut server = Server::new("Shop", Road::Link { url: "https://shop.example/mcp".into(), headers: BTreeMap::new() });
        server.learn(vec![tool("list", true, false), tool("buy", false, false), tool("refund", false, true)]);
        server
    }

    #[test]
    fn a_page_uses_only_the_tools_it_may_and_the_user_decides() {
        let mut server = shop();
        let mut desk = Desk::default();
        let ask = |server: &Server, desk: &Desk, name| way(server, Some(desk), name, Access::Ask);
        assert_eq!(ask(&server, &desk, "list"), Way::Ask("List".into(), true));
        assert_eq!(ask(&server, &desk, "buy"), Way::Ask("Buy".into(), false));
        assert!(matches!(ask(&server, &desk, "refund"), Way::No(_)));
        assert!(matches!(ask(&server, &desk, "unknown"), Way::No(_)));
        assert_eq!(way(&server, None, "buy", Access::Full), Way::Go);
        desk.free.insert("list".into());
        assert_eq!(ask(&server, &desk, "list"), Way::Go);
        desk.noes.insert("buy".into(), NOES);
        assert!(matches!(ask(&server, &desk, "buy"), Way::No(_)));
        server.set_rule("buy", Rule::Allow);
        assert_eq!(ask(&server, &desk, "buy"), Way::Go);
        desk.calls = CALLS;
        assert!(matches!(ask(&server, &desk, "buy"), Way::No(_)));
        server.set_rule("list", Rule::Off);
        assert!(matches!(way(&server, None, "list", Access::Full), Way::No(_)));
        server.on = false;
        assert!(matches!(way(&server, None, "buy", Access::Full), Way::No(_)));
    }

    #[test]
    fn a_closed_page_stops_what_it_started() {
        let desk = Desk::default();
        let stop = desk.stop.clone();
        drop(desk);
        assert!(stop.load(Ordering::Relaxed));
    }

    #[test]
    fn a_question_shows_exactly_what_would_be_sent() {
        let input = json!({ "item_name": "Tea", "count": 2 });
        let ask = Ask { number: 1, id: Value::Null, wish: Wish::Tool { name: "buy".into(), title: "Buy".into(), input, reads: false } };
        assert_eq!(ask.title("Shop"), "Shop wants to use “Buy”");
        let words = ask.words();
        assert!(words.contains("Count: 2") && words.contains("Item name: Tea"), "{words}");
        assert!(key("s", 4, 1) != key("s", 41, 0) && is(&key("s", 4, 1)) && !is("msg-4"));
    }
}
