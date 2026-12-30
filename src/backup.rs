use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{OsRng, rand_core::RngCore};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;

use crate::crypto::VaultKey;
use crate::mcp::Server;
use crate::pagelib::{self, Saved};
use crate::personal::{Document, Person, Personal, Profile};
use crate::projects::Project;
use crate::skills::{self, Draft, Origin};
use crate::state::{AppSettings, ChatSession, Joined, MemoryItem, SharedState};

pub const EXTENSION: &str = "orryn";
pub const SHORTEST: usize = 8;

const MARK: &[u8; 8] = b"ORRYNBK1";
const SALT: usize = 16;
const HEAD: usize = MARK.len() + SALT + 8;
const MEMORY_KIB: u32 = 64 * 1024;
const ROUNDS: u32 = 3;
const MOST_MEMORY_KIB: u32 = 256 * 1024;
const MOST_ROUNDS: u32 = 12;
const LARGEST_PART: u64 = 256 * 1024 * 1024;
const PICTURES: &str = "pictures/";
const SKILLS: &str = "skills/";
const COPIES: &str = "documents/";

const CHATS_PART: &str = "chats.json";
const MEMORIES_PART: &str = "memories.json";
const PAGES_PART: &str = "pages.json";
const SETTINGS_PART: &str = "settings.json";
const SERVICES_PART: &str = "services.json";
const PROJECTS_PART: &str = "projects.json";
const SKILLS_PART: &str = "skills.json";
const PROFILE_PART: &str = "profile.json";
const PEOPLE_PART: &str = "people.json";
const PAPERS_PART: &str = "documents.json";

#[derive(Default, Serialize, Deserialize)]
pub struct Contents {
    pub memories: Vec<MemoryItem>,
    pub chats: Vec<ChatSession>,
    pub pages: Vec<Saved>,
    pub settings: Option<AppSettings>,
    pub services: Vec<Server>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(skip)]
    pub personal: Personal,
    #[serde(skip)]
    pub skills: Vec<Draft>,
    #[serde(skip)]
    pub pictures: Vec<(String, Vec<u8>)>,
}

#[derive(Serialize, Deserialize)]
struct Listed {
    name: String,
    about: String,
    source: String,
    own: bool,
    files: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Added {
    pub chats: usize,
    pub projects: usize,
    pub memories: usize,
    pub pages: usize,
    pub services: usize,
    pub skills: usize,
    pub personal: Joined,
}

impl Added {
    pub fn words(self) -> String {
        let count = |some: usize, one: &str, many: &str| match some {
            0 => None,
            1 => Some(format!("1 {one}")),
            _ => Some(format!("{some} {many}")),
        };
        let parts: Vec<String> = [
            count(self.chats, "chat", "chats"),
            count(self.projects, "project", "projects"),
            count(self.memories, "memory", "memories"),
            self.personal.about.then(|| "your details".to_string()),
            count(self.personal.people, "person", "people"),
            count(self.personal.papers, "document", "documents"),
            count(self.pages, "saved page", "saved pages"),
            count(self.services, "service", "services"),
            count(self.skills, "skill", "skills"),
        ]
        .into_iter()
        .flatten()
        .collect();
        match &parts[..] {
            [] => "Everything in this backup was already here".into(),
            [one] => format!("Brought back {one}"),
            [first @ .., last] => format!("Brought back {} and {last}", first.join(", ")),
        }
    }
}

fn unlock_key(password: &str, salt: &[u8], memory: u32, rounds: u32) -> Result<VaultKey, String> {
    if !(8..=MOST_MEMORY_KIB).contains(&memory) || !(1..=MOST_ROUNDS).contains(&rounds) {
        return Err("This backup file is damaged".into());
    }
    let params = Params::new(memory, rounds, 1, Some(32)).map_err(|e| e.to_string())?;
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut key[..])
        .map_err(|e| e.to_string())?;
    Ok(VaultKey::from_bytes(*key))
}

pub fn seal(contents: &Contents, password: &str) -> Result<Vec<u8>, String> {
    let plain = Zeroizing::new(pack(contents)?);
    let mut salt = [0u8; SALT];
    OsRng.fill_bytes(&mut salt);
    let key = unlock_key(password, &salt, MEMORY_KIB, ROUNDS)?;
    let mut out = Vec::with_capacity(HEAD + plain.len() + 64);
    out.extend_from_slice(MARK);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&MEMORY_KIB.to_le_bytes());
    out.extend_from_slice(&ROUNDS.to_le_bytes());
    out.extend(key.encrypt(&plain)?);
    Ok(out)
}

pub fn open(file: &[u8], password: &str) -> Result<Contents, String> {
    if file.len() <= HEAD || &file[..MARK.len()] != MARK {
        return Err("This is not an Orryn backup".into());
    }
    let number = |at: usize| u32::from_le_bytes([file[at], file[at + 1], file[at + 2], file[at + 3]]);
    let salt = &file[MARK.len()..MARK.len() + SALT];
    let key = unlock_key(password, salt, number(HEAD - 8), number(HEAD - 4))?;
    let plain = key
        .decrypt(&file[HEAD..])
        .map(Zeroizing::new)
        .map_err(|_| "Wrong password, or the file is damaged".to_string())?;
    unpack(&plain)
}

fn pack(contents: &Contents) -> Result<Vec<u8>, String> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())
    };
    let json = |value: serde_json::Result<Vec<u8>>| value.map_err(|e| e.to_string());
    put(CHATS_PART, &json(serde_json::to_vec(&contents.chats))?)?;
    put(MEMORIES_PART, &json(serde_json::to_vec(&contents.memories))?)?;
    put(PAGES_PART, &json(serde_json::to_vec(&contents.pages))?)?;
    put(SETTINGS_PART, &json(serde_json::to_vec(&contents.settings))?)?;
    put(SERVICES_PART, &json(serde_json::to_vec(&contents.services))?)?;
    put(PROJECTS_PART, &json(serde_json::to_vec(&contents.projects))?)?;
    put(PROFILE_PART, &json(serde_json::to_vec(&contents.personal.profile))?)?;
    put(PEOPLE_PART, &json(serde_json::to_vec(&contents.personal.people))?)?;
    put(PAPERS_PART, &json(serde_json::to_vec(&contents.personal.papers))?)?;
    for copy in contents.personal.papers.iter().flat_map(|paper| &paper.copies).filter(|copy| !copy.bytes.is_empty()) {
        put(&format!("{COPIES}{}", copy.id), &copy.bytes)?;
    }
    let listed: Vec<Listed> = contents
        .skills
        .iter()
        .map(|skill| Listed {
            name: skill.name.clone(),
            about: skill.about.clone(),
            source: skill.source.clone(),
            own: skill.own,
            files: skill.files.iter().map(|(path, _)| path.clone()).collect(),
        })
        .collect();
    put(SKILLS_PART, &json(serde_json::to_vec(&listed))?)?;
    for skill in &contents.skills {
        for (path, bytes) in &skill.files {
            put(&format!("{SKILLS}{}/{path}", skill.name), bytes)?;
        }
    }
    for (id, bytes) in &contents.pictures {
        put(&format!("{PICTURES}{id}"), bytes)?;
    }
    zip.finish().map(Cursor::into_inner).map_err(|e| e.to_string())
}

fn unpack(plain: &[u8]) -> Result<Contents, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(plain)).map_err(|e| e.to_string())?;
    let mut read = |name: &str| -> Result<Vec<u8>, String> {
        let file = zip.by_name(name).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(LARGEST_PART).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    };
    fn part<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
        serde_json::from_slice(bytes).map_err(|e| format!("This backup needs a newer Orryn ({e})"))
    }
    fn later<T: DeserializeOwned + Default>(bytes: Result<Vec<u8>, String>) -> Result<T, String> {
        bytes.map_or_else(|_| Ok(T::default()), |bytes| part(&bytes))
    }
    let mut contents = Contents {
        chats: part(&read(CHATS_PART)?)?,
        memories: part(&read(MEMORIES_PART)?)?,
        pages: part(&read(PAGES_PART)?)?,
        settings: part(&read(SETTINGS_PART)?)?,
        services: later(read(SERVICES_PART))?,
        projects: later(read(PROJECTS_PART))?,
        personal: Personal {
            profile: later::<Profile>(read(PROFILE_PART))?,
            people: later::<Vec<Person>>(read(PEOPLE_PART))?,
            papers: later::<Vec<Document>>(read(PAPERS_PART))?,
            locked: false,
        },
        ..Contents::default()
    };
    for copy in contents.personal.papers.iter_mut().flat_map(|paper| &mut paper.copies) {
        copy.bytes = read(&format!("{COPIES}{}", copy.id)).unwrap_or_default().into();
    }
    let listed: Vec<Listed> = later(read(SKILLS_PART))?;
    for one in listed {
        let files = one.files.into_iter().map(|path| Ok((path.clone(), read(&format!("{SKILLS}{}/{path}", one.name))?)));
        contents.skills.push(Draft {
            files: files.collect::<Result<_, String>>()?,
            name: skills::name_of(&one.name),
            about: one.about,
            source: one.source,
            own: one.own,
            warnings: Vec::new(),
        });
    }
    let wanted: HashSet<String> = contents
        .chats
        .iter()
        .flat_map(crate::state::pictures)
        .map(|picture| picture.id.clone())
        .collect();
    for id in wanted {
        if let Ok(bytes) = read(&format!("{PICTURES}{id}")) {
            contents.pictures.push((id, bytes));
        }
    }
    Ok(contents)
}

pub fn gather(state: &SharedState) -> Contents {
    let (memories, chats, projects, settings, services, skills, mut personal) = {
        let state = state.read();
        let services = state.servers.iter().map(Server::without_secrets).collect();
        let (projects, personal) = (state.projects.clone(), state.personal.clone());
        (state.memories.clone(), state.sessions.clone(), projects, state.settings.clone(), services, state.skills.clone(), personal)
    };
    for copy in personal.papers.iter_mut().flat_map(|paper| &mut paper.copies) {
        copy.bytes = state.read().copy_of(copy).unwrap_or_default();
    }
    let skills =
        skills.iter().filter(|skill| skill.origin != Origin::Other).filter_map(|skill| skill.draft().ok()).collect();
    let ids: HashSet<String> =
        chats.iter().flat_map(crate::state::pictures).map(|picture| picture.id.clone()).collect();
    let pictures = ids
        .into_iter()
        .filter_map(|id| crate::state::read_picture(&id).map(|bytes| (id, bytes.to_vec())))
        .collect();
    Contents { memories, chats, pages: pagelib::list(), settings: Some(settings), services, projects, personal, skills, pictures }
}

pub fn restore(contents: Contents, state: &SharedState) -> Result<Added, String> {
    let added = restore_in(contents, state, &skills::home())?;
    crate::state::refresh_skills(state);
    Ok(added)
}

fn restore_in(contents: Contents, state: &SharedState, home: &Path) -> Result<Added, String> {
    let Contents { memories, chats, pages, settings, services, projects, personal, skills, pictures } = contents;
    let pages = pagelib::add(pages);
    let mut state = state.write();
    let memories = state.add_memories(memories)?;
    let chats = state.add_sessions(chats, &pictures)?;
    let projects = state.add_projects(projects);
    let personal = state.add_personal(personal)?;
    let mut fresh = 0;
    for skill in skills.iter().filter(|skill| !skill.name.is_empty() && !home.join(&skill.name).exists()) {
        skill.install_in(home)?;
        let on = settings.as_ref().and_then(|theirs| theirs.skills.get(&skill.name)).copied().unwrap_or(true);
        state.turn_skill(&skill.name, on);
        fresh += 1;
    }
    let mut joined = 0;
    for service in services {
        if !state.servers.iter().any(|known| known.without_secrets().way == service.way) {
            state.add_server(service.without_secrets());
            joined += 1;
        }
    }
    if let Some(settings) = settings {
        state.settings.take_from(settings);
        state.save_settings();
    }
    Ok(Added { chats, projects, memories, pages, services: joined, skills: fresh, personal })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{OrrynState, SavedMessage};
    use std::sync::Arc;

    fn state() -> SharedState {
        Arc::new(parking_lot::RwLock::new(OrrynState::ephemeral()))
    }

    fn chat(id: &str, title: &str, at: i64) -> ChatSession {
        ChatSession {
            id: id.into(),
            title: title.into(),
            updated_at: at,
            messages: vec![SavedMessage { id: 1, user: true, body: "नमस्ते, hello".into(), ..Default::default() }],
            pinned: true,
            folder: Some("Work".into()),
            ..Default::default()
        }
    }

    fn sample() -> SharedState {
        let from = state();
        {
            let mut from = from.write();
            from.add_memory("Likes tea").unwrap();
            from.sessions = vec![chat("a", "Trip", 20), chat("b", "Budget", 10)];
            from.settings.size = 125;
            from.change_project("Work", |work| {
                work.instruct("Be brief");
                work.add(crate::projects::File::new("plan.txt", "Two weeks")).unwrap();
            });
            from.settings.active_model = Some("theirs".into());
            from.settings.web_search = true;
        }
        from
    }

    #[test]
    fn a_backup_comes_back_whole_on_another_device() {
        let file = seal(&gather(&sample()), "correct horse").unwrap();
        assert!(!file.windows(9).any(|part| part == b"Likes tea"));
        let to = state();
        to.write().settings.active_model = Some("mine".into());
        let added = restore(open(&file, "correct horse").unwrap(), &to).unwrap();
        assert_eq!((added.chats, added.memories, added.projects), (2, 1, 1));
        let to = to.read();
        assert_eq!(to.memories[0].text, "Likes tea");
        assert_eq!(to.sessions[0].title, "Trip");
        let work = to.project("Work").unwrap();
        assert_eq!((work.instructions.as_str(), &*work.files[0].text), ("Be brief", "Two weeks"));
        assert!(to.sessions[0].pinned && to.sessions[0].folder.as_deref() == Some("Work"));
        assert_eq!(to.sessions[0].messages[0].body, "नमस्ते, hello");
        assert_eq!((to.settings.size, to.settings.web_search), (125, true));
        assert_eq!(to.settings.active_model.as_deref(), Some("mine"));
    }

    #[test]
    fn restoring_adds_and_never_overwrites_newer_work() {
        let to = state();
        {
            let mut to = to.write();
            to.add_memory("Likes tea").unwrap();
            to.sessions = vec![chat("a", "Trip, changed later", 50), chat("c", "Only here", 40)];
        }
        let file = seal(&gather(&sample()), "correct horse").unwrap();
        let added = restore(open(&file, "correct horse").unwrap(), &to).unwrap();
        assert_eq!((added.chats, added.memories), (1, 0));
        let titles: Vec<String> = to.read().sessions.iter().map(|one| one.title.clone()).collect();
        assert_eq!(titles, ["Trip, changed later", "Only here", "Budget"]);
        let again = restore(open(&file, "correct horse").unwrap(), &to).unwrap();
        assert_eq!(again.words(), "Everything in this backup was already here");
    }

    #[test]
    fn services_and_skills_come_back_without_their_secrets() {
        use crate::mcp::Way;
        let from = state();
        let (old, new) = (crate::testutil::TempDir::new(), crate::testutil::TempDir::new());
        let (there, here) = (old.path(), new.path());
        let mut draft = Draft::write("मेरी रिपोर्ट", "Weekly report", "Write five points").unwrap();
        draft.files.push(("notes/tone.md".into(), b"Be kind".to_vec()));
        draft.install_in(there).unwrap();
        {
            let mut from = from.write();
            let headers = [("Authorization".to_string(), "Bearer private-key".to_string())].into();
            from.add_server(Server::new("Notes", Way::Link { url: "https://notes.example/mcp".into(), headers }));
            let env = [("TOKEN".to_string(), "private-key".to_string())].into();
            let mut files = Server::new("Files", Way::Local { command: "npx".into(), args: vec!["files".into()], env });
            files.learn(vec![crate::mcp::Tool { name: "read".into(), ..Default::default() }]);
            from.add_server(files);
            from.skills = vec![skills::Skill {
                name: draft.name.clone(),
                about: draft.about.clone(),
                folder: there.join(&draft.name),
                ..Default::default()
            }];
            from.settings.skills.insert(draft.name.clone(), false);
        }
        let contents = gather(&from);
        assert!(!String::from_utf8_lossy(&serde_json::to_vec(&contents).unwrap()).contains("private-key"));
        let file = seal(&contents, "correct horse").unwrap();
        let to = state();
        let added = restore_in(open(&file, "correct horse").unwrap(), &to, here).unwrap();
        assert_eq!(added.words(), "Brought back 2 services and 1 skill");
        assert_eq!(std::fs::read(here.join(&draft.name).join("notes/tone.md")).unwrap(), b"Be kind");
        {
            let to = to.read();
            assert!(to.servers[0].on && !to.servers[1].on, "a program must be allowed again on a new computer");
            assert!(to.servers[1].tools.is_empty(), "turning it on must ask before it runs");
            assert_eq!(to.settings.skills.get(&draft.name), Some(&false));
        }
        let program = to.read().servers[1].id.clone();
        to.write().change_server(&program, |server| {
            if let Way::Local { env, .. } = &mut server.way {
                env.insert("TOKEN".into(), "typed again".into());
            }
        });
        let again = restore_in(open(&file, "correct horse").unwrap(), &to, here).unwrap();
        assert_eq!(again.words(), "Everything in this backup was already here");
    }

    #[test]
    fn personal_details_and_document_scans_come_back() {
        use crate::personal::{Copy, Owner, Sort};
        let from = state();
        {
            let mut from = from.write();
            from.change_profile(|me| me.name = "Sara Khan".into()).unwrap();
            from.keep_person(Person { id: "o".into(), name: "Omar Khan".into(), photo: vec![5; 9].into(), ..Person::default() }).unwrap();
            let owner = Some(Owner { id: "o".into(), name: "Omar Khan".into() });
            let copies = vec![Copy::new("front.jpg", b"a private scan".to_vec().into())];
            from.keep_paper(Document { sort: Sort::Passport, number: "X1234567".into(), owner, copies, ..Document::default() }).unwrap();
        }
        let file = seal(&gather(&from), "correct horse").unwrap();
        let to = state();
        let added = restore(open(&file, "correct horse").unwrap(), &to).unwrap();
        assert_eq!(added.words(), "Brought back your details, 1 person and 1 document");
        {
            let to = to.read();
            assert_eq!(to.personal.titles()[0].1, "Passport (Omar Khan)");
            assert_eq!(to.personal.people[0].photo[..], [5; 9]);
            let paper = &to.personal.papers[0];
            assert_eq!((paper.number.as_str(), &to.copy_of(&paper.copies[0]).unwrap()[..]), ("X1234567", &b"a private scan"[..]));
        }
        let again = restore(open(&file, "correct horse").unwrap(), &to).unwrap();
        assert_eq!(again.words(), "Everything in this backup was already here");
    }

    #[test]
    fn a_backup_from_an_older_orryn_still_opens() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in [(CHATS_PART, "[]"), (MEMORIES_PART, "[]"), (PAGES_PART, "[]"), (SETTINGS_PART, "null")] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let contents = unpack(&zip.finish().unwrap().into_inner()).unwrap();
        assert!(contents.services.is_empty() && contents.skills.is_empty() && contents.projects.is_empty());
        assert!(contents.personal.empty());
    }

    #[test]
    fn a_wrong_password_or_a_changed_file_opens_nothing() {
        let mut file = seal(&gather(&sample()), "correct horse").unwrap();
        assert!(open(&file, "wrong horse").is_err_and(|e| e.contains("Wrong password")));
        assert!(open(b"hello there, this is only a text file", "x").is_err_and(|e| e.contains("not an Orryn backup")));
        let last = file.len() - 1;
        file[last] ^= 1;
        assert!(open(&file, "correct horse").is_err());
        file[HEAD - 8..HEAD - 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(open(&file, "correct horse").is_err_and(|e| e.contains("damaged")));
    }

    #[test]
    fn what_came_back_is_said_plainly() {
        let words = |chats, memories, pages| Added { chats, memories, pages, ..Added::default() }.words();
        assert_eq!(words(1, 0, 0), "Brought back 1 chat");
        assert_eq!(words(3, 1, 2), "Brought back 3 chats, 1 memory and 2 saved pages");
    }
}
