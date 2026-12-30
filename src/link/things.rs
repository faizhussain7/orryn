use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{hex, wire};
use crate::genui::UiBlock;
use crate::personal::{Document, Person, Profile, about::ME};
use crate::projects::Project;
use crate::state::{ChatSession, MemoryItem, SavedMessage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    Chat,
    Memory,
    Project,
    About,
    Person,
    Paper,
}

impl Kind {
    pub const ALL: [Self; 6] = [Self::Chat, Self::Memory, Self::Project, Self::About, Self::Person, Self::Paper];
}

pub const TALKS: [Kind; 3] = [Kind::Chat, Kind::Memory, Kind::Project];
pub const ABOUT: [Kind; 2] = [Kind::About, Kind::Person];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Own {
    pub about: bool,
    pub papers: bool,
}

impl Own {
    pub fn none(&self) -> bool {
        *self == Self::default()
    }

    fn kinds(self) -> BTreeSet<Kind> {
        let about = ABOUT.into_iter().filter(|_| self.about);
        about.chain(self.papers.then_some(Kind::Paper)).collect()
    }
}

pub fn shared(talks: bool, own: Own) -> BTreeSet<Kind> {
    TALKS.into_iter().filter(|_| talks).chain(own.kinds()).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Key {
    pub kind: Kind,
    pub id: String,
}

impl Key {
    pub fn new(kind: Kind, id: &str) -> Self {
        Self { kind, id: id.to_string() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Thing {
    Chat(ChatSession),
    Memory(MemoryItem),
    Project(Project),
    About(Profile),
    Person(Person),
    Paper(Document),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub key: Key,
    pub print: String,
    pub at: i64,
    #[serde(default)]
    pub loose: bool,
    #[serde(default)]
    pub busy: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grave {
    pub key: Key,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tie {
    pub with: String,
    pub key: Key,
    pub mine: String,
    pub theirs: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Index {
    pub entries: Vec<Entry>,
    pub gone: BTreeSet<Key>,
    pub room: usize,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub kinds: BTreeSet<Kind>,
}

impl Index {
    pub fn only(mut self, kinds: &BTreeSet<Kind>) -> Self {
        self.entries.retain(|entry| kinds.contains(&entry.key.kind));
        self.gone.retain(|key| kinds.contains(&key.kind));
        self
    }
}

#[derive(Serialize, Deserialize)]
pub struct Found {
    pub print: String,
    pub thing: Thing,
}

#[derive(Serialize, Deserialize)]
pub struct Change {
    pub key: Key,
    pub over: Option<String>,
    pub thing: Option<Thing>,
}

pub fn print(one: &impl Serialize) -> String {
    let words = serde_json::to_vec(one).unwrap_or_default();
    hex(&wire::digest(&[&words])[..16])
}

impl Thing {
    pub fn key(&self) -> Key {
        match self {
            Self::Chat(one) => Key::new(Kind::Chat, &one.id),
            Self::Memory(one) => Key::new(Kind::Memory, &one.id),
            Self::Project(one) => Key::new(Kind::Project, &one.id),
            Self::About(_) => Key::new(Kind::About, ME),
            Self::Person(one) => Key::new(Kind::Person, &one.id),
            Self::Paper(one) => Key::new(Kind::Paper, &one.id),
        }
    }

    pub fn print(&self) -> String {
        match self {
            Self::Chat(one) => print(one),
            Self::Memory(one) => print(one),
            Self::Project(one) => print(one),
            Self::About(one) => print(one),
            Self::Person(one) => print(one),
            Self::Paper(one) => print(one),
        }
    }

    pub fn missing(&mut self) -> Vec<(&str, &mut Arc<[u8]>)> {
        let all: Vec<(&str, &mut Arc<[u8]>)> = match self {
            Self::Chat(chat) => {
                let aside = chat.aside.iter_mut().map(|aside| &mut aside.message);
                let blocks = chat.messages.iter_mut().chain(aside).flat_map(|message| &mut message.blocks);
                let shown = blocks.filter_map(|block| match block {
                    UiBlock::Gallery { items, .. } => Some(items),
                    _ => None,
                });
                shown.flatten().map(|picture| (picture.id.as_str(), &mut picture.bytes)).collect()
            }
            Self::Paper(paper) => paper.copies.iter_mut().map(|copy| (copy.id.as_str(), &mut copy.bytes)).collect(),
            _ => Vec::new(),
        };
        all.into_iter().filter(|(_, bytes)| bytes.is_empty()).collect()
    }

    pub fn blend(self, other: Self) -> (Self, Option<Self>) {
        match (self, other) {
            (Self::Chat(mine), Self::Chat(theirs)) => {
                let (kept, copy) = blend_chats(mine, theirs);
                (Self::Chat(kept), copy.map(Self::Chat))
            }
            (Self::Project(mine), Self::Project(theirs)) => {
                let (mut kept, other) = if mine.updated_at >= theirs.updated_at { (mine, theirs) } else { (theirs, mine) };
                kept.absorb(other);
                (Self::Project(kept), None)
            }
            (Self::About(mine), Self::About(theirs)) => (Self::About(mine.blend(theirs)), None),
            (Self::Person(mine), Self::Person(theirs)) if mine.changed_at > theirs.changed_at => (Self::Person(mine), None),
            (Self::Paper(mine), Self::Paper(theirs)) if mine.changed_at > theirs.changed_at => (Self::Paper(mine), None),
            (_, theirs) => (theirs, None),
        }
    }
}

fn blend_chats(mine: ChatSession, theirs: ChatSession) -> (ChatSession, Option<ChatSession>) {
    let same = |one: &SavedMessage, two: &SavedMessage| one.user == two.user && one.body == two.body;
    let along = mine.messages.iter().zip(&theirs.messages).all(|(one, two)| same(one, two));
    let size = |chat: &ChatSession| if along { chat.messages.len() } else { 0 };
    let ahead = (size(&mine), mine.updated_at) >= (size(&theirs), theirs.updated_at);
    let (mut kept, other) = if ahead { (mine, theirs) } else { (theirs, mine) };
    kept.pinned |= other.pinned;
    if kept.folder.is_none() {
        kept.folder.clone_from(&other.folder);
    }
    if other.named && !kept.named {
        kept.named = true;
        kept.title.clone_from(&other.title);
    }
    let copy = (!along).then(|| ChatSession {
        id: uuid::Uuid::new_v4().to_string(),
        title: format!("{} (copy)", other.title),
        named: true,
        pinned: false,
        ..other
    });
    (kept, copy)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Take,
    Give,
    Blend,
    Drop,
    Lose,
    Tie,
    Untie,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub key: Key,
    pub act: Act,
    pub mine: Option<String>,
    pub theirs: Option<String>,
}

#[derive(Default)]
struct Sides<'a> {
    mine: Option<&'a Entry>,
    theirs: Option<&'a Entry>,
    tie: Option<&'a Tie>,
}

pub fn plan(here: &Index, there: &Index, ties: &[Tie]) -> Vec<Plan> {
    let mut all: BTreeMap<&Key, Sides> = BTreeMap::new();
    for entry in &here.entries {
        all.entry(&entry.key).or_default().mine = Some(entry);
    }
    for entry in &there.entries {
        all.entry(&entry.key).or_default().theirs = Some(entry);
    }
    for tie in ties {
        all.entry(&tie.key).or_default().tie = Some(tie);
    }
    let mut plans: Vec<(i64, Plan)> = Vec::new();
    for (key, Sides { mine, theirs, tie }) in all {
        if mine.into_iter().chain(theirs).any(|entry| entry.busy) {
            continue;
        }
        let at = mine.into_iter().chain(theirs).map(|entry| entry.at).max().unwrap_or(0);
        let (mine, theirs) = (mine.map(|one| one.print.clone()), theirs.map(|one| one.print.clone()));
        let gone = (here.gone.contains(key), there.gone.contains(key));
        if let Some(act) = act(mine.as_deref(), theirs.as_deref(), tie, gone) {
            plans.push((at, Plan { key: key.clone(), act, mine, theirs }));
        }
    }
    plans.sort_by_key(|(at, plan)| (plan.key.kind, std::cmp::Reverse(*at)));
    plans.into_iter().map(|(_, plan)| plan).collect()
}

fn act(mine: Option<&str>, theirs: Option<&str>, tie: Option<&Tie>, gone: (bool, bool)) -> Option<Act> {
    let fresh = |now: &str, side: fn(&Tie) -> &str| tie.is_none_or(|tie| side(tie) != now);
    match (mine, theirs) {
        (Some(mine), Some(theirs)) => {
            match (fresh(mine, |tie| &tie.mine), fresh(theirs, |tie| &tie.theirs)) {
                (false, false) => None,
                _ if mine == theirs => Some(Act::Tie),
                (true, false) => Some(Act::Give),
                (false, true) => Some(Act::Take),
                (true, true) => Some(Act::Blend),
            }
        }
        (Some(mine), None) if fresh(mine, |tie| &tie.mine) => Some(Act::Give),
        (Some(_), None) => gone.1.then_some(Act::Lose),
        (None, Some(theirs)) if fresh(theirs, |tie| &tie.theirs) => Some(Act::Take),
        (None, Some(_)) => gone.0.then_some(Act::Drop),
        (None, None) => tie.map(|_| Act::Untie),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tie(mine: &str, theirs: &str) -> Tie {
        Tie { with: String::new(), key: Key::new(Kind::Chat, "a"), mine: mine.into(), theirs: theirs.into() }
    }

    #[test]
    fn every_case_of_two_sides_has_one_answer() {
        let known = tie("1", "2");
        let old = Some(&known);
        for (mine, theirs, tie, gone, wanted) in [
            (Some("1"), Some("2"), old, (false, false), None),
            (Some("3"), Some("2"), old, (false, false), Some(Act::Give)),
            (Some("1"), Some("3"), old, (false, false), Some(Act::Take)),
            (Some("3"), Some("4"), old, (false, false), Some(Act::Blend)),
            (Some("3"), Some("3"), old, (false, false), Some(Act::Tie)),
            (Some("3"), Some("3"), None, (false, false), Some(Act::Tie)),
            (Some("3"), Some("4"), None, (false, false), Some(Act::Blend)),
            (Some("1"), None, None, (false, true), Some(Act::Give)),
            (None, Some("1"), None, (true, false), Some(Act::Take)),
            (Some("1"), None, old, (false, true), Some(Act::Lose)),
            (Some("1"), None, old, (false, false), None),
            (Some("3"), None, old, (false, true), Some(Act::Give)),
            (None, Some("2"), old, (true, false), Some(Act::Drop)),
            (None, Some("2"), old, (false, false), None),
            (None, Some("3"), old, (true, false), Some(Act::Take)),
            (None, None, old, (true, true), Some(Act::Untie)),
        ] {
            assert_eq!(act(mine, theirs, tie, gone), wanted, "{mine:?} {theirs:?} {gone:?}");
        }
    }
}
