use std::io::Read;
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;
use url::form_urlencoded;

use super::{Challenge, Fault, Server, Way, wire};
use crate::loopback::{Gate, Shut, challenge, secret, value};
use crate::net::Failure;
use crate::reader::is_public;
use crate::support::CLIENT;

const LARGEST: u64 = 512 * 1024;
const EARLY: i64 = 60;
const HOPS: usize = 3;

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder(10, 25).redirects(0).build());

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Client {
    pub issuer: String,
    pub id: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub port: u16,
    #[serde(default)]
    pub typed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Pass {
    pub access: String,
    #[serde(default)]
    pub refresh: String,
    #[serde(default)]
    pub until: i64,
    #[serde(default)]
    pub scope: String,
    pub issuer: String,
    pub renews_at: String,
    pub resource: String,
}

impl Pass {
    pub fn old(&self) -> bool {
        self.until > 0 && chrono::Utc::now().timestamp() + EARLY >= self.until
    }
}

struct Keeper {
    issuer: String,
    authorize: String,
    token: String,
    register: Option<String>,
    reads_pages: bool,
    names_itself: bool,
    offline: bool,
    methods: Vec<String>,
}

pub struct Door {
    keeper: Keeper,
    resource: String,
    scope: String,
}

pub fn link_of(server: &Server) -> Option<&str> {
    match &server.way {
        Way::Link { url, .. } => Some(url),
        Way::Local { .. } => None,
    }
}

fn allowed(url: &str, near: bool) -> bool {
    match Url::parse(url) {
        Ok(parsed) if parsed.scheme() == "https" => near || is_public(url),
        Ok(parsed) => near && parsed.scheme() == "http" && !is_public(url),
        Err(_) => false,
    }
}

fn document(url: &str, near: bool) -> Option<Value> {
    let mut at = url.to_string();
    for _ in 0..=HOPS {
        if !allowed(&at, near) {
            return None;
        }
        let answer = AGENT.get(&at).set("Accept", "application/json").set("MCP-Protocol-Version", wire::MODERN).call().ok()?;
        if !(300..400).contains(&answer.status()) {
            return serde_json::from_reader(answer.into_reader().take(LARGEST)).ok();
        }
        at = Url::parse(&at).ok()?.join(answer.header("location")?).ok()?.to_string();
    }
    None
}

pub fn well_known(url: &str, name: &str) -> Vec<String> {
    let Ok(url) = Url::parse(url) else {
        return Vec::new();
    };
    let origin = url.origin().ascii_serialization();
    let path = url.path().trim_end_matches('/');
    let mut all = vec![format!("{origin}/.well-known/{name}{path}")];
    if !path.is_empty() {
        all.push(format!("{origin}/.well-known/{name}"));
    }
    all
}

pub fn keeper_pages(issuer: &str) -> Vec<String> {
    let Ok(url) = Url::parse(issuer) else {
        return Vec::new();
    };
    let origin = url.origin().ascii_serialization();
    let path = url.path().trim_end_matches('/');
    let mut all = vec![
        format!("{origin}/.well-known/oauth-authorization-server{path}"),
        format!("{origin}/.well-known/openid-configuration{path}"),
    ];
    if !path.is_empty() {
        all.push(format!("{origin}{path}/.well-known/openid-configuration"));
    }
    all
}

pub fn covers(resource: &str, link: &str) -> bool {
    let (Ok(resource), Ok(link)) = (Url::parse(resource), Url::parse(link)) else {
        return false;
    };
    let whole = resource.path().trim_end_matches('/');
    resource.origin() == link.origin()
        && link.path().strip_prefix(whole).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn keeper(issuer: &str, near: bool) -> Option<Keeper> {
    let found = keeper_pages(issuer)
        .iter()
        .filter_map(|page| document(page, near))
        .find(|found| found["issuer"] == issuer)?;
    let place = |key: &str| found[key].as_str().filter(|url| allowed(url, near)).map(str::to_string);
    let has = |key: &str, value: &str| found[key].as_array().is_some_and(|all| all.iter().any(|one| one == value));
    has("code_challenge_methods_supported", "S256").then_some(())?;
    Some(Keeper {
        issuer: issuer.to_string(),
        authorize: place("authorization_endpoint")?,
        token: place("token_endpoint")?,
        register: place("registration_endpoint"),
        reads_pages: found["client_id_metadata_document_supported"] == true,
        names_itself: found["authorization_response_iss_parameter_supported"] == true,
        offline: has("scopes_supported", "offline_access"),
        methods: found["token_endpoint_auth_methods_supported"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|one| one.as_str().map(str::to_string))
            .collect(),
    })
}

pub fn door(link: &str, challenge: &Challenge) -> Option<Door> {
    let near = !is_public(link);
    let page = match &challenge.metadata {
        Some(page) => document(page, near),
        None => well_known(link, "oauth-protected-resource").iter().find_map(|page| document(page, near)),
    };
    let page = page.filter(|page| page["resource"].as_str().is_some_and(|resource| covers(resource, link)));
    let resource = match &page {
        Some(page) => page["resource"].as_str()?.to_string(),
        None => link.split('#').next()?.to_string(),
    };
    let issuers: Vec<String> = match &page {
        Some(page) => {
            page["authorization_servers"].as_array()?.iter().filter_map(|one| one.as_str().map(str::to_string)).collect()
        }
        None => {
            let origin = Url::parse(link).ok()?.origin().ascii_serialization();
            vec![format!("{origin}/"), origin]
        }
    };
    let keeper = issuers.iter().find_map(|issuer| keeper(issuer, near))?;
    let listed = page.as_ref().and_then(|page| page["scopes_supported"].as_array()).map(|all| {
        all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")
    });
    Some(Door { scope: challenge.scope.clone().or(listed).unwrap_or_default(), keeper, resource })
}

impl Door {
    pub fn issuer(&self) -> &str {
        &self.keeper.issuer
    }

    fn client(&self, known: Option<&Client>, port: u16) -> Result<Client, Fault> {
        if let Some(known) = known.filter(|known| {
            known.issuer == self.keeper.issuer && (known.typed || known.port == port)
        }) {
            return Ok(Client { port, ..known.clone() });
        }
        if self.keeper.reads_pages && document(CLIENT, false).is_some_and(|page| page["client_id"] == CLIENT) {
            let issuer = self.keeper.issuer.clone();
            return Ok(Client { issuer, id: CLIENT.into(), port, ..Client::default() });
        }
        let Some(register) = &self.keeper.register else {
            return Err(Fault::Client(self.keeper.issuer.clone()));
        };
        let asked = json!({
            "client_name": "Orryn",
            "client_uri": crate::support::HOME,
            "application_type": "native",
            "redirect_uris": [back_to(port)],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        });
        let answer = AGENT.post(register).set("Accept", "application/json").set("Content-Type", "application/json");
        let given: Value = match answer.send_string(&asked.to_string()) {
            Ok(answer) => serde_json::from_reader(answer.into_reader().take(LARGEST)).unwrap_or_default(),
            Err(ureq::Error::Status(..)) => return Err(Fault::Client(self.keeper.issuer.clone())),
            Err(error) => return Err(Fault::Said(Failure::from(error).to_string())),
        };
        let text = |key: &str| given[key].as_str().unwrap_or_default().to_string();
        let made = Client {
            issuer: self.keeper.issuer.clone(),
            id: text("client_id"),
            secret: text("client_secret"),
            method: text("token_endpoint_auth_method"),
            port,
            typed: false,
        };
        if made.id.is_empty() { Err(Fault::Client(self.keeper.issuer.clone())) } else { Ok(made) }
    }

    fn method(&self, client: &Client) -> String {
        let knows = |method: &str| self.keeper.methods.iter().any(|one| one == method);
        match client.method.as_str() {
            "" if client.secret.is_empty() => "none".into(),
            "" if knows("client_secret_post") => "client_secret_post".into(),
            "" => "client_secret_basic".into(),
            method => method.into(),
        }
    }

    pub fn enter(
        &self,
        server: &Server,
        stop: &AtomicBool,
        show: &dyn Fn(&str),
    ) -> Result<(Client, Pass), Fault> {
        let known = server.client.as_ref();
        let kept = known.filter(|known| known.issuer == self.keeper.issuer).map_or(0, |known| known.port);
        let gate = Gate::open(kept).map_err(Fault::Said)?;
        let port = gate.port;
        let mut client = self.client(known, port)?;
        client.method = self.method(&client);
        let (state, verifier) = (secret(), secret());
        let mut page = Url::parse(&self.keeper.authorize).map_err(|error| Fault::Said(error.to_string()))?;
        let scope = self.scopes(server);
        {
            let mut query = page.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &client.id)
                .append_pair("redirect_uri", &back_to(port))
                .append_pair("code_challenge", &challenge(&verifier))
                .append_pair("code_challenge_method", "S256")
                .append_pair("state", &state)
                .append_pair("resource", &self.resource);
            if !scope.is_empty() {
                query.append_pair("scope", &scope);
            }
            if self.keeper.offline {
                query.append_pair("prompt", "consent");
            }
        }
        show(page.as_str());
        let code = gate.wait(stop, |asked| self.judge(asked, &state)).map_err(|shut| match shut {
            Shut::Stopped => Fault::Stopped,
            Shut::Said(words) => Fault::Said(words),
        })??;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &back_to(port)),
            ("code_verifier", &verifier),
            ("resource", &self.resource),
        ];
        let given = exchange(&self.keeper.token, &client, &form)?;
        Ok((client, pass(&given, None, &self.keeper.issuer, &self.keeper.token, &self.resource, &scope)?))
    }

    fn scopes(&self, server: &Server) -> String {
        let before = server.pass.as_ref().filter(|pass| pass.issuer == self.keeper.issuer);
        let mut all: Vec<&str> = self.scope.split_whitespace().collect();
        all.extend(before.iter().flat_map(|pass| pass.scope.split_whitespace()));
        if self.keeper.offline {
            all.push("offline_access");
        }
        let mut seen = std::collections::HashSet::new();
        all.retain(|scope| seen.insert(*scope));
        all.join(" ")
    }

    pub fn judge(&self, asked: &str, state: &str) -> Option<Result<String, Fault>> {
        let query = asked.strip_prefix("/callback?")?;
        let find = |key: &str| value(query, key);
        if find("state").as_deref() != Some(state) {
            return None;
        }
        let from = find("iss");
        if from.is_none() && self.keeper.names_itself || from.is_some_and(|from| from != self.keeper.issuer) {
            return Some(Err(Fault::Said("Sign-in was stopped, because the answer came from somewhere else".into())));
        }
        if let Some(code) = find("code") {
            return Some(Ok(code));
        }
        let why = find("error_description").or(find("error")).unwrap_or_default();
        Some(Err(Fault::Said(match find("error").as_deref() {
            Some("access_denied") => "Sign-in was cancelled".into(),
            _ => format!("The service did not sign you in: {}", wire::plain(&why, 200)),
        })))
    }
}

fn back_to(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

fn exchange(place: &str, client: &Client, form: &[(&str, &str)]) -> Result<Value, Fault> {
    let mut form = form.to_vec();
    let mut call = AGENT.post(place).set("Accept", "application/json");
    if client.method == "client_secret_basic" {
        let coded = |text: &str| form_urlencoded::byte_serialize(text.as_bytes()).collect::<String>();
        let both = format!("{}:{}", coded(&client.id), coded(&client.secret));
        call = call.set("Authorization", &format!("Basic {}", STANDARD.encode(both)));
    } else {
        form.push(("client_id", &client.id));
        if client.method == "client_secret_post" {
            form.push(("client_secret", &client.secret));
        }
    }
    match call.send_form(&form) {
        Ok(answer) => serde_json::from_reader(answer.into_reader().take(LARGEST))
            .map_err(|_| Fault::Said("The service answered the sign-in in a way Orryn cannot read".into())),
        Err(ureq::Error::Status(_, answer)) => {
            let given: Value = serde_json::from_reader(answer.into_reader().take(LARGEST)).unwrap_or_default();
            let why = given["error_description"].as_str().or(given["error"].as_str()).unwrap_or("no reason given");
            Err(Fault::Said(format!("The service did not sign you in: {}", wire::plain(why, 200))))
        }
        Err(error) => Err(Fault::Offline(Failure::from(error).to_string())),
    }
}

fn pass(
    given: &Value,
    before: Option<&Pass>,
    issuer: &str,
    renews_at: &str,
    resource: &str,
    scope: &str,
) -> Result<Pass, Fault> {
    let text = |key: &str| given[key].as_str().filter(|text| !text.is_empty()).map(str::to_string);
    let access = text("access_token")
        .filter(|access| access.bytes().all(|b| (0x21..0x7f).contains(&b)))
        .ok_or_else(|| Fault::Said("The service did not give a sign-in key".into()))?;
    if text("token_type").is_some_and(|kind| !kind.eq_ignore_ascii_case("bearer")) {
        return Err(Fault::Said("The service uses a kind of sign-in that Orryn does not know".into()));
    }
    let lasts = given["expires_in"].as_i64().or_else(|| given["expires_in"].as_str()?.parse().ok());
    Ok(Pass {
        access,
        refresh: text("refresh_token").or_else(|| before.map(|before| before.refresh.clone())).unwrap_or_default(),
        until: lasts.map_or(0, |lasts| chrono::Utc::now().timestamp() + lasts.clamp(0, 366 * 86_400)),
        scope: text("scope").unwrap_or_else(|| scope.to_string()),
        issuer: issuer.to_string(),
        renews_at: renews_at.to_string(),
        resource: resource.to_string(),
    })
}

pub fn renewed(client: &Client, old: &Pass) -> Result<Pass, Fault> {
    if old.refresh.is_empty() || client.issuer != old.issuer {
        return Err(Fault::SignIn(Challenge::default()));
    }
    let form = [("grant_type", "refresh_token"), ("refresh_token", &old.refresh), ("resource", &old.resource)];
    match exchange(&old.renews_at, client, &form) {
        Ok(given) => pass(&given, Some(old), &old.issuer, &old.renews_at, &old.resource, &old.scope),
        Err(Fault::Said(_)) => Err(Fault::SignIn(Challenge::default())),
        Err(fault) => Err(fault),
    }
}

#[test]
fn the_public_page_describes_this_app() {
    let page: Value = serde_json::from_str(include_str!("../../docs/client.json")).unwrap();
    assert_eq!(page["client_id"], CLIENT);
    assert_eq!(page["redirect_uris"], json!([back_to(80).replace(":80/", "/")]));
    assert_eq!((page["application_type"].as_str(), page["token_endpoint_auth_method"].as_str()), (Some("native"), Some("none")));
}

#[cfg(test)]
pub fn sample_door(issuer: &str, names_itself: bool) -> Door {
    Door {
        keeper: Keeper {
            issuer: issuer.into(),
            authorize: format!("{issuer}/authorize"),
            token: format!("{issuer}/token"),
            register: None,
            reads_pages: false,
            names_itself,
            offline: false,
            methods: Vec::new(),
        },
        resource: "https://mcp.example.com/mcp".into(),
        scope: String::new(),
    }
}
