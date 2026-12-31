use std::io::{Cursor, Read, Seek};
use std::path::Path;

use url::Url;

use super::{DEPTH, Draft, FILES, LARGEST_PAGE, PAGE, gather, inside, name_of, read, skipped};
use crate::bundle::{self, Bundle, Reader};
use crate::reader::is_public;

const LARGEST_DOWNLOAD: u64 = 60 * 1024 * 1024;
const LARGEST_SKILL: u64 = 10 * 1024 * 1024;
const LARGEST_ALL: u64 = 40 * 1024 * 1024;
const MOST: usize = 80;
const SCRIPTS: &[&str] =
    &["sh", "bash", "zsh", "py", "js", "mjs", "ts", "rb", "pl", "ps1", "bat", "cmd", "exe", "dll", "so", "dylib", "jar", "applescript"];

#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Repo { owner: String, name: String, at: String, path: String, skill: Option<String> },
    File(String),
}

pub fn place(text: &str) -> Option<Place> {
    let mut words: Vec<&str> = text.split_whitespace().skip_while(|word| *word != "add").skip(1).collect();
    if words.is_empty() {
        words = text.split_whitespace().collect();
    }
    let flag = words.iter().position(|word| ["--skill", "-s"].contains(word));
    let wanted = flag.and_then(|at| words.get(at + 1)).map(|name| name_of(name));
    if let Some(at) = flag {
        words.drain(at..(at + 2).min(words.len()));
    }
    let link = words.iter().find(|word| !word.starts_with('-'))?;
    let link = link.trim_matches(['"', '\'', '<', '>']);
    if link.contains("://") {
        return from_url(link, wanted);
    }
    let (link, named) = match link.split_once('@') {
        Some((link, named)) => (link, Some(name_of(named))),
        None => (link, None),
    };
    let first = link.split('/').next()?;
    if first.contains('.') {
        return from_url(&format!("https://{link}"), wanted.or(named));
    }
    repo(link.split('/').collect(), "HEAD", named.or(wanted))
}

fn repo(parts: Vec<&str>, at: &str, skill: Option<String>) -> Option<Place> {
    let plain = |part: &&str| {
        !part.is_empty() && *part != "." && *part != ".." && part.chars().all(|c| c.is_alphanumeric() || "-_. ".contains(c))
    };
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    if parts.len() < 2 || !parts.iter().all(plain) {
        return None;
    }
    let mut path = parts[2..].join("/");
    if path.to_lowercase().ends_with("skill.md") {
        path = path.rsplit_once('/').map(|(folder, _)| folder.to_string()).unwrap_or_default();
    }
    Some(Place::Repo {
        owner: parts[0].into(),
        name: parts[1].trim_end_matches(".git").into(),
        at: at.into(),
        path,
        skill: skill.filter(|name| !name.is_empty()),
    })
}

fn from_url(link: &str, skill: Option<String>) -> Option<Place> {
    let url = Url::parse(link).ok()?;
    if url.scheme() != "https" && is_public(link) || !["https", "http"].contains(&url.scheme()) {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(url.path()).decode_utf8_lossy();
    let parts: Vec<&str> = decoded.split('/').filter(|part| !part.is_empty()).collect();
    match (url.host_str()?.trim_start_matches("www."), &parts[..]) {
        ("github.com", [owner, name, "tree" | "blob" | "raw", at, path @ ..]) => {
            repo([&[*owner, *name], path].concat(), at, skill)
        }
        ("github.com", [owner, name]) => repo(vec![owner, name], "HEAD", skill),
        ("raw.githubusercontent.com", [owner, name, "refs", "heads", at, path @ ..] | [owner, name, at, path @ ..]) => {
            repo([&[*owner, *name], path].concat(), at, skill)
        }
        ("skills.sh", [owner, name, rest @ ..]) => {
            repo(vec![owner, name], "HEAD", rest.first().map(|name| name_of(name)).or(skill))
        }
        _ => Some(Place::File(url.to_string())),
    }
}

pub fn from_text(text: &str) -> Result<Bundle, String> {
    let place = place(text).ok_or("Use a link to a skill, or a GitHub name like owner/project")?;
    match place {
        Place::File(url) => {
            let shown = crate::browse::host_of(&url);
            from_bytes(download(&url)?, &shown)
        }
        Place::Repo { owner, name, at, path, skill } => {
            let link = |at: &str| {
                let at = crate::tools::pct_encode(at);
                format!("https://codeload.github.com/{}/{}/zip/{at}", crate::tools::pct_encode(&owner), crate::tools::pct_encode(&name))
            };
            let bytes = download(&link(&at)).map_err(|problem| match problem.as_str() {
                "404" => format!("There is no public project {owner}/{name} on GitHub"),
                _ => problem,
            })?;
            let source = format!("github.com/{owner}/{name}");
            let found = archive(Cursor::new(bytes), &source, &|root| {
                let inner = root.split_once('/').map_or("", |(_, inner)| inner);
                path.is_empty() || inner == path || inner.strip_prefix(&path).is_some_and(|rest| rest.starts_with('/'))
            })?;
            match skill {
                Some(skill) => {
                    let one = found.skills.into_iter().find(|draft| draft.name == skill);
                    let one = one.ok_or_else(|| format!("{owner}/{name} has no skill called {skill}"))?;
                    Ok(Bundle { skills: vec![one], source, ..Bundle::default() })
                }
                None => Ok(found),
            }
        }
    }
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let answer = match crate::net::call(crate::net::shared(10, 60).get(url)) {
        Ok(answer) => answer,
        Err(crate::net::Failure::Refused(404)) => return Err("404".into()),
        Err(failure) => return Err(failure.to_string()),
    };
    let mut bytes = Vec::new();
    answer
        .into_reader()
        .take(LARGEST_DOWNLOAD + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| crate::net::LOST.to_string())?;
    if bytes.len() as u64 > LARGEST_DOWNLOAD {
        return Err("This download is too big for a skill".into());
    }
    Ok(bytes)
}

pub fn from_bytes(bytes: Vec<u8>, source: &str) -> Result<Bundle, String> {
    if bytes.starts_with(b"PK") {
        return archive(Cursor::new(bytes), source, &|_| true);
    }
    let text = String::from_utf8(bytes).map_err(|_| "This file is not a skill. Use a .zip, a .skill or a SKILL.md file")?;
    if text.trim_start().starts_with('{') {
        let names = [bundle::SERVICES.to_string()];
        return bundle::read(&names, "", source, &|_| true, &mut |_, _| Ok(Some(text.clone().into_bytes())));
    }
    let one = draft("", vec![(PAGE.into(), text.into_bytes())], source)?;
    Ok(Bundle { skills: vec![one], source: source.into(), ..Bundle::default() })
}

pub fn from_folder(folder: &Path) -> Result<Bundle, String> {
    let named = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let mut names = Vec::new();
    gather(folder, folder, FILES * MOST, &mut names);
    names.extend(bundle::TOP.into_iter().filter(|name| name.starts_with('.') && folder.join(name).is_file()).map(str::to_string));
    bundle::read(&names, &named, "This computer", &|_| true, &mut |name, most| {
        let file = std::fs::File::open(folder.join(name)).map_err(|error| format!("{name} could not be read: {error}"))?;
        let mut bytes = Vec::new();
        file.take(most + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        Ok(Some(bytes))
    })
}

fn archive(from: impl Read + Seek, source: &str, wanted: &dyn Fn(&str) -> bool) -> Result<Bundle, String> {
    const DAMAGED: &str = "This archive is damaged";
    let mut zip = zip::ZipArchive::new(from).map_err(|_| DAMAGED)?;
    let names: Vec<String> = zip
        .file_names()
        .filter_map(|name| name.ok().map(std::borrow::Cow::into_owned))
        .filter(|name| !name.ends_with('/'))
        .collect();
    bundle::read(&names, "", source, wanted, &mut |name, most| {
        let file = zip.by_name(name).map_err(|_| DAMAGED)?;
        if file.is_symlink() {
            return Ok(None);
        }
        let mut bytes = Vec::new();
        file.take(most + 1).read_to_end(&mut bytes).map_err(|_| DAMAGED)?;
        Ok(Some(bytes))
    })
}

pub fn drafts(
    names: &[String],
    top: &str,
    source: &str,
    wanted: &dyn Fn(&str) -> bool,
    open: &mut Reader,
) -> Result<Vec<Draft>, String> {
    let folder_of = |name: &str| name.rsplit_once('/').map_or(String::new(), |(folder, _)| folder.to_string());
    let is_page = |name: &str| name.rsplit('/').next().is_some_and(|last| last.eq_ignore_ascii_case(PAGE));
    let mut roots: Vec<String> = names.iter().filter(|name| is_page(name)).map(|name| folder_of(name)).collect();
    roots.sort_by_key(|root| std::cmp::Reverse(root.len()));
    roots.dedup();
    let root_of = |name: &str| {
        roots.iter().find(|root| root.is_empty() || name.strip_prefix(root.as_str()).is_some_and(|rest| rest.starts_with('/')))
    };
    let mut chosen: Vec<&String> = roots.iter().filter(|root| wanted(root)).collect();
    chosen.sort();
    let mut total = 0;
    let mut found = Vec::new();
    for root in chosen.iter().take(MOST) {
        let mut files = Vec::new();
        let mut size = 0;
        for name in names.iter().filter(|name| root_of(name) == Some(root)) {
            let path = name[root.len()..].trim_start_matches('/');
            let page = path.eq_ignore_ascii_case(PAGE);
            if !page && (path.split('/').any(skipped) || path.split('/').count() > DEPTH || files.len() >= FILES) {
                continue;
            }
            let most = if page { LARGEST_PAGE } else { LARGEST_SKILL };
            let Some(bytes) = open(name, most)? else { continue };
            size += bytes.len() as u64;
            total += bytes.len() as u64;
            if bytes.len() as u64 > most || size > LARGEST_SKILL || total > LARGEST_ALL {
                return Err("This is too big for a skill".into());
            }
            files.push((if page { PAGE.into() } else { path.to_string() }, bytes));
        }
        let named = root.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or(top);
        match draft(named, files, source) {
            Ok(one) => found.push(one),
            Err(problem) if chosen.len() == 1 => return Err(problem),
            Err(_) => {}
        }
    }
    let mut known = std::collections::HashSet::new();
    found.retain(|draft| known.insert(draft.name.clone()));
    Ok(found)
}

pub fn draft(folder: &str, mut files: Vec<(String, Vec<u8>)>, source: &str) -> Result<Draft, String> {
    let page = files.iter_mut().find(|(path, _)| path == PAGE).ok_or("There is no SKILL.md in it")?;
    let text = String::from_utf8_lossy(&page.1).into_owned();
    let clean: String = text.chars().filter(|c| *c == '\r' || !crate::tools::hidden(*c)).collect();
    let joined = |c: char| matches!(c, '\u{200c}' | '\u{200d}' | '\u{feff}');
    let hid = text.chars().filter(|c| *c != '\r' && crate::tools::hidden(*c) && !joined(*c)).count();
    if hid > 0 {
        page.1 = clean.clone().into_bytes();
    }
    let head = read(&clean)?;
    let name = if head.name.is_empty() { name_of(folder) } else { head.name };
    if name.is_empty() {
        return Err("This skill has no name".into());
    }
    files.retain(|(path, _)| inside(path).is_some());
    let scripts = files
        .iter()
        .filter(|(path, _)| path.rsplit_once('.').is_some_and(|(_, end)| SCRIPTS.contains(&end.to_lowercase().as_str())))
        .count();
    let mut warnings = Vec::new();
    match scripts {
        0 => {}
        1 => warnings.push("It has 1 script. Add it only if you trust who made it".into()),
        many => warnings.push(format!("It has {many} scripts. Add it only if you trust who made it")),
    }
    if commands(&head.body).iter().any(|line| crate::platform::shell::risky(line)) {
        warnings.push("It tells Orryn to run commands that can change or delete things".into());
    }
    if hid > 0 {
        warnings.push("It had hidden characters. They were removed".into());
    }
    Ok(Draft { name, about: head.about, source: source.to_string(), own: false, warnings, files })
}

fn commands(body: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = false;
    for line in body.lines() {
        if line.trim_start().starts_with("```") {
            open = !open;
        } else if open {
            found.push(line.trim().trim_start_matches("$ ").to_string());
        }
    }
    found
}
