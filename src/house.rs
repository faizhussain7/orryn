use serde::{Deserialize, Serialize};

use crate::browse;
use crate::tools::ToolCall;
use crate::tools::trial::Act;

pub const BARRED: &str = "NOT DONE. The user has a rule that Orryn stays away from this app, site or folder. Do not look for another way to it. Go on without it, or say that their rule is in the way.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum About {
    #[default]
    Folder,
    Site,
    App,
}

impl About {
    pub const ALL: [Self; 3] = [Self::Folder, Self::Site, Self::App];

    pub fn title(self) -> &'static str {
        match self {
            Self::Folder => "Folder",
            Self::Site => "Site",
            Self::App => "App",
        }
    }

    pub fn means(self, allow: bool) -> &'static str {
        match (self, allow) {
            (Self::Folder, true) => "Orryn saves and changes files here without asking",
            (Self::Folder, false) => "Orryn never changes files here",
            (Self::Site, true) => "Orryn opens this site without asking",
            (Self::Site, false) => "Orryn never opens this site",
            (Self::App, true) => "Orryn uses this app without asking first",
            (Self::App, false) => "Orryn never opens or uses this app",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HouseRule {
    pub about: About,
    pub name: String,
    pub allow: bool,
}

impl HouseRule {
    pub fn new(about: About, typed: &str, allow: bool) -> Result<Self, String> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Err(format!("Write the name of the {}", about.title().to_lowercase()));
        }
        let name = match about {
            About::Folder => crate::files::named_folder(typed)?,
            About::Site => {
                let host = browse::address(typed).map(|url| browse::host_of(&url)).filter(|host| host.contains('.'));
                host.ok_or("Write the site's address, such as example.com")?
            }
            About::App => typed.to_string(),
        };
        Ok(Self { about, name, allow })
    }

    fn like(&self, other: &Self) -> bool {
        self.about == other.about && self.name.eq_ignore_ascii_case(&other.name)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct House(Vec<HouseRule>);

fn inside(path: &str, folder: &str, exact: bool) -> bool {
    let same = |a: &str, b: &str| if exact { a == b } else { a.to_lowercase() == b.to_lowercase() };
    let mut parts = path.split('/');
    folder.split('/').all(|part| parts.next().is_some_and(|here| same(here, part)))
}

fn under(host: &str, site: &str) -> bool {
    host.strip_suffix(site).is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

fn plain(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

impl House {
    pub fn rules(&self) -> &[HouseRule] {
        &self.0
    }

    pub fn set(&mut self, rule: HouseRule) {
        match self.0.iter_mut().find(|known| known.like(&rule)) {
            Some(known) => *known = rule,
            None => self.0.push(rule),
        }
    }

    pub fn drop(&mut self, rule: &HouseRule) {
        self.0.retain(|known| known != rule);
    }

    fn closest(&self, about: About, fits: impl Fn(&HouseRule) -> bool) -> Option<bool> {
        self.0
            .iter()
            .filter(|rule| rule.about == about && fits(rule))
            .max_by_key(|rule| (rule.name.len(), !rule.allow))
            .map(|rule| rule.allow)
    }

    pub fn folder(&self, path: &str) -> Option<bool> {
        self.closest(About::Folder, |rule| inside(path, &rule.name, rule.allow))
    }

    pub fn site(&self, url: &str) -> Option<bool> {
        let host = browse::host_of(url);
        self.closest(About::Site, |rule| under(&host, &rule.name))
    }

    pub fn bars_site(&self, url: &str) -> bool {
        self.site(url) == Some(false)
    }

    pub fn app(&self, id: &str, name: &str) -> Option<bool> {
        let (id, name) = (plain(id), plain(name));
        self.closest(About::App, |rule| [&id, &name].contains(&&plain(&rule.name)))
    }

    pub fn bars_command(&self, command: &str, folder: &str) -> bool {
        let command = command.to_lowercase();
        let words: Vec<&str> = command.split(|c: char| c.is_whitespace() || "/\\\"'`;|&()<>=~".contains(c)).collect();
        let place = (!folder.is_empty()).then(|| crate::files::named_folder(folder).unwrap_or_else(|_| folder.to_string()));
        place.is_some_and(|place| self.folder(&place) == Some(false))
            || self.0.iter().filter(|rule| !rule.allow).any(|rule| {
                let name = rule.name.to_lowercase();
                match rule.about {
                    About::Folder => command.contains(&name) || name.rsplit('/').next().is_some_and(|last| words.contains(&last)),
                    About::Site => words.iter().any(|word| under(&browse::host_of(word), &name)),
                    About::App => false,
                }
            })
    }

    pub fn on(&self, call: &ToolCall) -> Option<bool> {
        if self.0.is_empty() {
            return None;
        }
        match call {
            ToolCall::WriteFile { path, .. } | ToolCall::EditFile { path, .. } => self.folder(&crate::files::place(path)?),
            ToolCall::CheckCode { path } => self.folder(&crate::files::place(path)?).filter(|allow| !allow),
            ToolCall::Trial(trial) => self.folder(&trial.origin()?).filter(|allow| !allow || trial.act == Act::Keep),
            ToolCall::RunCommand(run) => self.bars_command(&run.command, &run.folder).then_some(false),
            ToolCall::Browse { url, .. } if browse::searched(url).is_none() => self.site(url),
            ToolCall::ReadPage { urls, .. } => {
                let each: Vec<Option<bool>> = urls.iter().map(|url| self.site(url)).collect();
                [true, false].into_iter().find(|all| !each.is_empty() && each.iter().all(|one| *one == Some(*all)))
            }
            ToolCall::UseApp { app: name, .. } | ToolCall::OpenApp { name } => self.app("", name),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Run;

    fn house(rules: &[(About, &str, bool)]) -> House {
        let mut house = House::default();
        for (about, name, allow) in rules {
            house.set(HouseRule { about: *about, name: (*name).into(), allow: *allow });
        }
        house
    }

    #[test]
    fn a_folder_rule_holds_for_all_that_is_inside_and_the_closest_one_counts() {
        let house = house(&[(About::Folder, "Documents/Work", true), (About::Folder, "Documents/Work/Taxes", false)]);
        assert_eq!(house.folder("Documents/Work/notes.md"), Some(true));
        assert_eq!(house.folder("Documents/Work/Taxes/2025.txt"), Some(false));
        assert_eq!(house.folder("documents/work/TAXES/2025.txt"), Some(false));
        for outside in ["Documents/Workshop/notes.md", "Documents/notes.md", "Work/notes.md"] {
            assert_eq!(house.folder(outside), None, "{outside}");
        }
    }

    #[test]
    fn a_site_rule_holds_for_its_parts_and_not_for_look_alikes() {
        let house = house(&[(About::Site, "example.com", false), (About::Site, "docs.example.com", true)]);
        for barred in ["https://example.com", "https://www.example.com/a?b", "https://shop.example.com:8443/x"] {
            assert!(house.bars_site(barred), "{barred}");
        }
        assert_eq!(house.site("https://docs.example.com/a"), Some(true));
        for other in ["https://notexample.com", "https://example.com.evil.org", "https://a.org/?to=example.com"] {
            assert_eq!(house.site(other), None, "{other}");
        }
    }

    #[test]
    fn a_new_rule_about_the_same_thing_takes_the_place_of_the_old_one() {
        let mut house = house(&[(About::App, "Mail", true), (About::App, "mail", false)]);
        assert_eq!(house.rules().len(), 1);
        assert_eq!(house.app("com.apple.mail", "Mail"), Some(false));
        let rule = house.rules()[0].clone();
        house.drop(&rule);
        assert!(house.rules().is_empty());
    }

    #[test]
    fn a_command_that_names_what_is_barred_is_barred() {
        let house = house(&[(About::Folder, "Documents/Taxes", false), (About::Site, "example.com", false)]);
        let barred = |command: &str| {
            house.on(&ToolCall::RunCommand(Run::plain(command))) == Some(false)
        };
        assert!(barred("rm ~/Documents/Taxes/a.txt") && barred("cd Documents; rm -r Taxes"));
        assert!(barred("curl https://www.example.com/a"));
        assert!(!barred("ls Documents") && !barred("echo taxesque") && !barred("curl https://example.org"));
    }

    #[test]
    fn what_was_typed_becomes_a_clean_rule() {
        let site = HouseRule::new(About::Site, " https://www.Example.com/page ", false).unwrap();
        assert_eq!(site.name, "example.com");
        assert!(HouseRule::new(About::Site, "example", false).is_err());
        assert!(HouseRule::new(About::App, "  ", true).is_err());
        assert!(HouseRule::new(About::Folder, "no-such-folder-93", true).is_err());
    }
}
