use serde::{Deserialize, Serialize};
use url::Url;

pub const MOST: usize = 12;
const LONGEST: usize = 300;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Site {
    LinkedIn,
    Instagram,
    X,
    Facebook,
    YouTube,
    TikTok,
    Snapchat,
    GitHub,
    Telegram,
    Email,
    #[default]
    Website,
}

impl Site {
    pub const ALL: [Self; 11] = [
        Self::LinkedIn,
        Self::Instagram,
        Self::X,
        Self::Facebook,
        Self::YouTube,
        Self::TikTok,
        Self::Snapchat,
        Self::GitHub,
        Self::Telegram,
        Self::Email,
        Self::Website,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::LinkedIn => "LinkedIn",
            Self::Instagram => "Instagram",
            Self::X => "X",
            Self::Facebook => "Facebook",
            Self::YouTube => "YouTube",
            Self::TikTok => "TikTok",
            Self::Snapchat => "Snapchat",
            Self::GitHub => "GitHub",
            Self::Telegram => "Telegram",
            Self::Email => "Email",
            Self::Website => "Website",
        }
    }

    fn hosts(self) -> &'static [&'static str] {
        match self {
            Self::LinkedIn => &["linkedin.com"],
            Self::Instagram => &["instagram.com"],
            Self::X => &["x.com", "twitter.com"],
            Self::Facebook => &["facebook.com", "fb.com"],
            Self::YouTube => &["youtube.com", "youtu.be"],
            Self::TikTok => &["tiktok.com"],
            Self::Snapchat => &["snapchat.com"],
            Self::GitHub => &["github.com"],
            Self::Telegram => &["t.me", "telegram.me"],
            Self::Email | Self::Website => &[],
        }
    }

    fn start(self) -> Option<&'static str> {
        Some(match self {
            Self::LinkedIn => "https://www.linkedin.com/in/",
            Self::Instagram => "https://www.instagram.com/",
            Self::X => "https://x.com/",
            Self::Facebook => "https://www.facebook.com/",
            Self::YouTube => "https://www.youtube.com/@",
            Self::TikTok => "https://www.tiktok.com/@",
            Self::Snapchat => "https://www.snapchat.com/add/",
            Self::GitHub => "https://github.com/",
            Self::Telegram => "https://t.me/",
            Self::Email | Self::Website => return None,
        })
    }

    fn at(host: &str) -> Option<Self> {
        let within = |known: &str| host.strip_suffix(known).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'));
        Self::ALL.into_iter().find(|site| site.hosts().iter().any(|known| within(known)))
    }
}

impl<'de> Deserialize<'de> for Site {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = String::deserialize(from)?;
        Ok(Self::ALL.into_iter().find(|site| format!("{site:?}") == name).unwrap_or_default())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Link {
    pub site: Site,
    pub at: String,
}

fn mail(text: &str) -> bool {
    let plain = !text.contains(['/', ':', ',', '<', '>']);
    let parts = text.split_once('@').filter(|(name, host)| !name.is_empty() && !host.contains('@'));
    plain && parts.is_some_and(|(_, host)| host.split('.').count() > 1 && host.split('.').all(|part| !part.is_empty()))
}

fn page(text: &str) -> Option<Url> {
    let whole = text.contains("://");
    let url = Url::parse(&if whole { text.to_string() } else { format!("https://{text}") }).ok()?;
    let host = url.host_str()?;
    (matches!(url.scheme(), "http" | "https") && host.contains('.') && url.username().is_empty()).then_some(url)
}

pub fn spotted(text: &str) -> Option<Site> {
    let text = text.trim();
    if mail(text) {
        return Some(Site::Email);
    }
    Site::at(page(text)?.host_str()?)
}

pub fn read(text: &str, picked: Option<Site>) -> Result<Link, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Write your username, or paste the link".into());
    }
    if text.len() > LONGEST || text.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("This is not one link. Paste only the link, without spaces".into());
    }
    if mail(text) {
        return Ok(Link { site: Site::Email, at: text.to_string() });
    }
    if picked == Some(Site::Email) {
        return Err("Write the whole address, like sara@example.com".into());
    }
    if let Some(mut url) = page(text) {
        let known = url.host_str().and_then(Site::at);
        if let Some(site) = known {
            if site != Site::Facebook {
                url.set_query(None);
            }
            url.set_fragment(None);
            return Ok(Link { site, at: url.into() });
        }
        if text.contains("://") || picked.and_then(Site::start).is_none() {
            return Ok(Link { site: Site::Website, at: url.into() });
        }
    }
    let site = picked.ok_or("Choose where this is, or paste the whole link")?;
    let start = site.start().ok_or("Write the whole link, like example.com")?;
    let name = text.trim_start_matches('@');
    let fits = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-');
    if name.is_empty() || !name.chars().all(fits) {
        return Err("This does not look like a username. Paste the whole link instead".into());
    }
    let at = Url::parse(&format!("{start}{name}")).map_err(|_| "This username could not be used".to_string())?;
    Ok(Link { site, at: at.into() })
}

impl Link {
    pub fn open(&self) -> String {
        if self.site == Site::Email { format!("mailto:{}", self.at) } else { self.at.clone() }
    }

    pub fn shown(&self) -> &str {
        let name = self.site.start().and_then(|start| self.at.strip_prefix(start)).map(|name| name.trim_end_matches('/'));
        match name.filter(|name| !name.is_empty() && !name.contains(['/', '?'])) {
            Some(name) => name,
            None => {
                let rest = self.at.split_once("://").map_or(self.at.as_str(), |(_, rest)| rest);
                rest.trim_start_matches("www.").trim_end_matches('/')
            }
        }
    }
}

pub fn tidied(links: Vec<Link>) -> Vec<Link> {
    let mut kept: Vec<Link> = Vec::new();
    for link in links {
        if !link.at.is_empty() && kept.len() < MOST && !kept.contains(&link) {
            kept.push(link);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_username_or_a_pasted_link_ends_at_the_same_place() {
        for (text, picked, site, at, shown) in [
            ("sara.khan", Some(Site::Instagram), Site::Instagram, "https://www.instagram.com/sara.khan", "sara.khan"),
            ("@sarak", Some(Site::TikTok), Site::TikTok, "https://www.tiktok.com/@sarak", "sarak"),
            ("https://www.linkedin.com/in/sara-khan/?utm_source=share", None, Site::LinkedIn, "https://www.linkedin.com/in/sara-khan/", "sara-khan"),
            ("instagram.com/sarak?igsh=abc", Some(Site::X), Site::Instagram, "https://instagram.com/sarak", "instagram.com/sarak"),
            ("https://twitter.com/sarak", None, Site::X, "https://twitter.com/sarak", "twitter.com/sarak"),
            ("https://www.facebook.com/profile.php?id=7", None, Site::Facebook, "https://www.facebook.com/profile.php?id=7", "facebook.com/profile.php?id=7"),
            ("sarakhan.example", None, Site::Website, "https://sarakhan.example/", "sarakhan.example"),
            ("sara@example.com", Some(Site::GitHub), Site::Email, "sara@example.com", "sara@example.com"),
            ("https://notgithub.com/sara", Some(Site::GitHub), Site::Website, "https://notgithub.com/sara", "notgithub.com/sara"),
        ] {
            let link = read(text, picked).unwrap();
            assert_eq!((link.site, link.at.as_str(), link.shown()), (site, at, shown), "{text}");
        }
        assert_eq!(read("sara@example.com", None).unwrap().open(), "mailto:sara@example.com");
    }

    #[test]
    fn what_is_not_a_link_is_refused_with_a_reason() {
        for (text, picked) in [
            ("", None),
            ("sarak", None),
            ("sarak", Some(Site::Website)),
            ("sarak", Some(Site::Email)),
            ("two words", Some(Site::X)),
            ("in/sara", Some(Site::LinkedIn)),
            ("javascript:alert(1)", Some(Site::Website)),
            ("file:///etc/hosts", Some(Site::Website)),
            ("@", Some(Site::X)),
        ] {
            assert!(read(text, picked).is_err(), "{text}");
        }
    }

    #[test]
    fn a_site_from_a_newer_orryn_stays_as_a_website() {
        let text = r#"[{"site":"GitHub","at":"https://github.com/s"},{"site":"Orbit","at":"https://orbit.example/s"}]"#;
        let all: Vec<Link> = serde_json::from_str(text).unwrap();
        assert_eq!((all[0].site, all[1].site), (Site::GitHub, Site::Website));
        for site in Site::ALL {
            assert_eq!(serde_json::from_str::<Site>(&serde_json::to_string(&site).unwrap()).unwrap(), site);
        }
    }
}
