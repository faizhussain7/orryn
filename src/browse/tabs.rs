use parking_lot::Mutex;

use super::{PHONE, Request, VIEW, change, host, look, open_fresh};
use crate::screen::Screen;

const LIVE: usize = if PHONE { 3 } else { 4 };

struct Tab {
    id: u64,
    url: String,
    title: String,
    live: bool,
}

struct Tabs {
    all: Vec<Tab>,
    at: usize,
    last: u64,
    recent: Vec<u64>,
}

static TABS: Mutex<Tabs> = Mutex::new(Tabs { all: Vec::new(), at: 0, last: 0, recent: Vec::new() });

impl Tabs {
    fn keep_current(&mut self) {
        let view = VIEW.lock().clone();
        if self.all.is_empty() {
            self.all.push(Tab { id: self.last, url: String::new(), title: String::new(), live: true });
            self.at = 0;
        }
        if let Some(tab) = self.all.get_mut(self.at).filter(|_| !view.url.is_empty()) {
            tab.url = view.url;
            tab.title = view.title;
        }
    }

    fn enter(&mut self, at: usize) -> Vec<u64> {
        self.at = at;
        self.all[at].live = true;
        let id = self.all[at].id;
        self.recent.retain(|one| *one != id);
        self.recent.push(id);
        self.trim()
    }

    fn trim(&mut self) -> Vec<u64> {
        let here = self.all[self.at].id;
        let mut resting = Vec::new();
        while self.all.iter().filter(|tab| tab.live).count() > LIVE {
            let age = |tab: &Tab| self.recent.iter().position(|one| *one == tab.id).map_or(0, |at| at + 1);
            let Some(oldest) = self.all.iter().filter(|tab| tab.live && tab.id != here).min_by_key(|tab| age(tab)).map(|tab| tab.id) else {
                break;
            };
            if let Some(tab) = self.all.iter_mut().find(|tab| tab.id == oldest) {
                tab.live = false;
            }
            resting.push(oldest);
        }
        resting
    }

    fn names(&self) -> Vec<String> {
        let name = |tab: &Tab| if tab.title.is_empty() { super::host_of(&tab.url) } else { super::short(&tab.title, 60) };
        self.all.iter().map(name).collect()
    }

    fn listing(&self) -> String {
        let line = |(at, tab): (usize, &Tab)| {
            let here = if at == self.at { "*" } else { "" };
            format!("{}{here} {} ({})", at + 1, super::short(&tab.title, 60), super::short(&tab.url, 100))
        };
        self.all.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")
    }
}

pub fn forget() {
    let mut tabs = TABS.lock();
    tabs.all.clear();
    tabs.recent.clear();
    tabs.at = 0;
    tabs.last = 0;
    drop(tabs);
    tell();
}

fn tell() {
    let (names, at) = {
        let tabs = TABS.lock();
        (tabs.names(), tabs.at)
    };
    change(|view| {
        view.tabs = names;
        view.tab = at;
    });
}

pub fn turn(at: usize) {
    if chosen(at + 1).is_ok() {
        let _ = turn_to(at);
        tell();
    }
}

pub fn leave(at: usize) {
    if chosen(at + 1).is_ok() {
        let _ = close(at);
        tell();
    }
}

pub fn rest() {
    for tab in &mut TABS.lock().all {
        tab.live = false;
    }
}

fn show(at: usize, tabs: &mut Tabs) -> (u64, String, String, bool) {
    let live = tabs.all[at].live;
    for id in tabs.enter(at) {
        host::drop_tab(id);
    }
    let tab = &tabs.all[at];
    host::tab(tab.id);
    (tab.id, tab.url.clone(), tab.title.clone(), live)
}

fn turn_to(at: usize) -> Result<(Screen, &'static str), String> {
    let (_, url, title, live) = show(at, &mut TABS.lock());
    if live {
        change(|view| {
            view.url.clone_from(&url);
            view.title = title;
        });
        if let Ok(screen) = look() {
            return Ok((screen, "It is as you left it."));
        }
    }
    Ok((open_fresh(&url, "")?, "It was loaded again."))
}

struct Told;

impl Drop for Told {
    fn drop(&mut self) {
        tell();
    }
}

pub fn run(request: &Request) -> Result<(Screen, String), String> {
    let _told = Told;
    act(request)
}

fn act(request: &Request) -> Result<(Screen, String), String> {
    if !VIEW.lock().live {
        return Err("The browser is closed. Use browse to open a page".into());
    }
    match request.action {
        "tab_list" => {
            let text = {
                let mut tabs = TABS.lock();
                tabs.keep_current();
                tabs.listing()
            };
            Ok((look()?, format!("Tabs (* is open now):\n{text}")))
        }
        "tab_switch" => {
            let at = chosen(request.item)?;
            let (screen, how) = turn_to(at)?;
            Ok((screen, format!("{how}\n{}", TABS.lock().listing())))
        }
        "tab_close" => close(chosen(request.item)?),
        _ => Err("Unknown tab action".into()),
    }
}

fn chosen(number: usize) -> Result<usize, String> {
    let mut tabs = TABS.lock();
    tabs.keep_current();
    number.checked_sub(1).filter(|at| *at < tabs.all.len()).ok_or_else(|| "There is no tab with that number".into())
}

pub fn open(url: &str, find: &str) -> Result<(Screen, String), String> {
    let _told = Told;
    {
        let mut tabs = TABS.lock();
        tabs.keep_current();
        tabs.last += 1;
        let id = tabs.last;
        tabs.all.push(Tab { id, url: url.to_string(), title: String::new(), live: true });
        let at = tabs.all.len() - 1;
        show(at, &mut tabs);
    }
    let screen = open_fresh(url, find)?;
    let mut tabs = TABS.lock();
    tabs.keep_current();
    Ok((screen, format!("Opened in a new tab.\n{}", tabs.listing())))
}

fn close(at: usize) -> Result<(Screen, String), String> {
    let next = {
        let mut tabs = TABS.lock();
        if tabs.all.len() == 1 {
            None
        } else {
            let here = at == tabs.at;
            let gone = tabs.all.remove(at);
            tabs.recent.retain(|one| *one != gone.id);
            if at < tabs.at || tabs.at >= tabs.all.len() {
                tabs.at = tabs.at.saturating_sub(1);
            }
            Some((here, tabs.at, gone.id))
        }
    };
    let Some((here, now, gone)) = next else {
        return Ok((look()?, "That was the only tab, so it stays open.".into()));
    };
    let screen = if here { turn_to(now)?.0 } else { look()? };
    host::drop_tab(gone);
    Ok((screen, format!("Tab closed.\n{}", TABS.lock().listing())))
}

#[cfg(test)]
mod tests {
    use super::{LIVE, Tab, Tabs};

    fn tabs(count: u64) -> Tabs {
        let all = (0..count).map(|id| Tab { id, url: format!("https://{id}.example"), title: String::new(), live: false }).collect();
        Tabs { all, at: 0, last: count - 1, recent: Vec::new() }
    }

    #[test]
    fn only_the_tab_used_longest_ago_goes_to_rest() {
        let mut tabs = tabs(6);
        for at in 0..LIVE {
            assert!(tabs.enter(at).is_empty(), "{at}");
        }
        assert_eq!(tabs.enter(LIVE), [0]);
        assert_eq!(tabs.enter(1), [] as [u64; 0], "it is still there");
        assert_eq!(tabs.enter(0), [2]);
        assert!(tabs.all[0].live && !tabs.all[2].live);
    }
}
