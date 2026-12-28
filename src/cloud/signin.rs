use std::io::Read;
use std::sync::LazyLock;
use std::sync::atomic::AtomicBool;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use parking_lot::Mutex;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use super::{Account, Service, said};
use crate::loopback::{Gate, Shut, challenge, secret, value};
use crate::net::Failure;
use crate::state::SharedState;

const LARGEST: u64 = 1024 * 1024;
const EARLY: i64 = 120;
const FIRST: &str = "dynamic_agent_client";
const KEEPER: &str = "https://auth.openai.com";
const PAGES: &str = "https://auth.openai.com/.well-known/openid-configuration";
const AUTHORIZE: &str = "https://auth.openai.com/api/accounts/authorize";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const RESOURCE: &str = "https://api.openai.com/v1";
const PLAN: &str = "chatgpt.tokens.use.direct";
const SCOPES: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PORT: u16 = 1455;
const AGAIN: &str = "Sign in to ChatGPT again. Open Settings, then Cloud models";

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder(10, 30).redirects(0).build());
static RENEWING: Mutex<()> = Mutex::new(());

type Left = Option<String>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub client: String,
    pub access: String,
    #[serde(default)]
    pub refresh: String,
    #[serde(default)]
    pub until: i64,
}

impl Plan {
    fn old(&self) -> bool {
        self.until > 0 && chrono::Utc::now().timestamp() + EARLY >= self.until
    }
}

fn left(shut: Shut) -> Left {
    match shut {
        Shut::Stopped => None,
        Shut::Said(words) => Some(words),
    }
}

pub fn judge(asked: &str, path: &str, state: &str) -> Option<Result<String, String>> {
    let query = asked.strip_prefix(path)?.strip_prefix('?')?;
    if value(query, "state").as_deref() != Some(state) {
        return None;
    }
    if value(query, "code").is_some_and(|code| !code.is_empty()) {
        return Some(Ok(query.to_string()));
    }
    Some(Err(match value(query, "error").as_deref() {
        Some("access_denied") => "Sign-in was cancelled".into(),
        error => {
            let why = value(query, "error_description").or(error.map(str::to_string)).unwrap_or_default();
            format!("You were not signed in. {}", said(&why)).trim().to_string()
        }
    }))
}

fn answer(sent: Result<ureq::Response, ureq::Error>) -> Result<Value, (u16, Value, String)> {
    let read = |answer: ureq::Response| serde_json::from_reader(answer.into_reader().take(LARGEST)).unwrap_or_default();
    match sent {
        Ok(answer) => Ok(read(answer)),
        Err(ureq::Error::Status(status, answer)) => {
            let body = read(answer);
            let why = body["error_description"].as_str().or(body["error"]["message"].as_str()).or(body["error"].as_str());
            let words = format!("You were not signed in. {}", said(why.unwrap_or("No reason was given")));
            Err((status, body, words))
        }
        Err(error) => Err((0, Value::Null, Failure::from(error).to_string())),
    }
}

pub fn openrouter(stop: &AtomicBool, show: &dyn Fn(&str)) -> Result<String, Left> {
    let gate = Gate::open(0).map_err(Some)?;
    let (state, verifier) = (secret(), secret());
    let mut page = Url::parse("https://openrouter.ai/auth").map_err(|error| Some(error.to_string()))?;
    page.query_pairs_mut()
        .append_pair("callback_url", &format!("http://localhost:{}/callback", gate.port))
        .append_pair("code_challenge", &challenge(&verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("key_label", "Orryn");
    show(page.as_str());
    let query = gate.wait(stop, |asked| judge(asked, "/callback", &state)).map_err(left)?.map_err(Some)?;
    let code = value(&query, "code").unwrap_or_default();
    let body = json!({ "code": code, "code_verifier": verifier, "code_challenge_method": "S256" });
    let link = format!("{}/auth/keys", Service::OpenRouter.facts().base);
    let given = answer(AGENT.post(&link).set("Content-Type", "application/json").send_string(&body.to_string()))
        .map_err(|(_, _, words)| Some(words))?;
    given["key"]
        .as_str()
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .ok_or_else(|| Some("OpenRouter did not give a key. Try again".into()))
}

pub fn chatgpt(stop: &AtomicBool, show: &dyn Fn(&str)) -> Result<Plan, Left> {
    let gate = Gate::open(PORT).map_err(Some)?;
    let back = format!("http://127.0.0.1:{}/auth/callback", gate.port);
    let (state, nonce, verifier) = (secret(), secret(), secret());
    let mut page = Url::parse(AUTHORIZE).map_err(|error| Some(error.to_string()))?;
    page.query_pairs_mut()
        .append_pair("client_id", FIRST)
        .append_pair("agent_name_hint", "Orryn")
        .append_pair("ext_agent_host_id", &format!("urn:uuid:{}", uuid::Uuid::new_v4()))
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &back)
        .append_pair("scope", SCOPES)
        .append_pair("resource", RESOURCE)
        .append_pair("state", &state)
        .append_pair("nonce", &nonce)
        .append_pair("code_challenge", &challenge(&verifier))
        .append_pair("code_challenge_method", "S256");
    show(page.as_str());
    let query = gate.wait(stop, |asked| judge(asked, "/auth/callback", &state)).map_err(left)?.map_err(Some)?;
    let code = value(&query, "code").unwrap_or_default();
    let client = value(&query, "client_id").filter(|id| !id.is_empty()).unwrap_or_else(|| FIRST.into());
    let form = [
        ("grant_type", "authorization_code"),
        ("client_id", client.as_str()),
        ("code", &code),
        ("code_verifier", &verifier),
        ("redirect_uri", &back),
        ("resource", RESOURCE),
    ];
    let given = answer(AGENT.post(TOKEN).set("Accept", "application/json").send_form(&form)).map_err(|(_, _, words)| Some(words))?;
    let scope = given["scope"].as_str().unwrap_or_default();
    if !scope.split_whitespace().any(|one| one == PLAN) {
        return Err(Some("This ChatGPT account does not let other apps use its plan".into()));
    }
    let keys = open_keys().map_err(Some)?;
    let now = chrono::Utc::now().timestamp();
    signed(given["id_token"].as_str().unwrap_or_default(), &keys)
        .filter(|claims| meant(claims, &client, &nonce, now))
        .ok_or_else(|| Some("The sign-in could not be checked. Try again".to_string()))?;
    plan(&given, &client, "").ok_or_else(|| Some("ChatGPT did not give a sign-in key. Try again".into()))
}

fn open_keys() -> Result<Value, String> {
    let page = answer(AGENT.get(PAGES).call()).map_err(|(_, _, words)| words)?;
    let link = page["jwks_uri"].as_str().filter(|link| link.starts_with(&format!("{KEEPER}/")));
    answer(AGENT.get(link.ok_or("The sign-in could not be checked")?).call()).map_err(|(_, _, words)| words)
}

pub fn signed(token: &str, keys: &Value) -> Option<Value> {
    let decode = |part: &str| URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok();
    let (words, seal) = token.rsplit_once('.')?;
    let (head, body) = words.split_once('.')?;
    let head: Value = serde_json::from_slice(&decode(head)?).ok()?;
    if head["alg"] != "RS256" {
        return None;
    }
    let key = keys["keys"].as_array()?.iter().find(|key| key["kid"] == head["kid"] && key["kty"] == "RSA")?;
    let part = |name: &str| decode(key[name].as_str()?);
    RsaPublicKeyComponents { n: part("n")?, e: part("e")? }
        .verify(&RSA_PKCS1_2048_8192_SHA256, words.as_bytes(), &decode(seal)?)
        .ok()?;
    serde_json::from_slice(&decode(body)?).ok()
}

pub fn meant(claims: &Value, client: &str, nonce: &str, now: i64) -> bool {
    let to = match &claims["aud"] {
        Value::Array(all) => all.iter().any(|one| one == client),
        one => one == client,
    };
    let from = claims["iss"].as_str().map(|from| from.trim_end_matches('/'));
    let fresh = claims["exp"].as_i64().is_some_and(|until| until + EARLY > now);
    to && from == Some(KEEPER) && fresh && claims["nonce"] == nonce
}

fn plan(given: &Value, client: &str, before: &str) -> Option<Plan> {
    let text = |key: &str| given[key].as_str().filter(|text| !text.is_empty() && text.bytes().all(|b| (0x21..0x7f).contains(&b)));
    Some(Plan {
        client: client.to_string(),
        access: text("access_token")?.to_string(),
        refresh: text("refresh_token").unwrap_or(before).to_string(),
        until: given["expires_in"].as_i64().map_or(0, |lasts| chrono::Utc::now().timestamp() + lasts.clamp(0, 366 * 86_400)),
    })
}

pub fn refresh(account: &mut Account, state: &SharedState) -> Result<(), String> {
    if account.plan.as_ref().is_some_and(Plan::old) { renew(account, state) } else { Ok(()) }
}

pub fn renew(account: &mut Account, state: &SharedState) -> Result<(), String> {
    let _one = RENEWING.lock();
    let kept = state.read().clouds.iter().find(|one| one.id == account.id).and_then(|one| one.plan.clone());
    let kept = kept.ok_or(AGAIN)?;
    if account.plan.as_ref().is_some_and(|used| used.access != kept.access) {
        account.plan = Some(kept);
        return Ok(());
    }
    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", kept.client.as_str()),
        ("refresh_token", &kept.refresh),
        ("resource", RESOURCE),
    ];
    let given = match answer(AGENT.post(TOKEN).set("Accept", "application/json").send_form(&form)) {
        Ok(given) => given,
        Err((400 | 401 | 403, ..)) => {
            state.write().change_cloud(&account.id, |account| account.plan = None);
            super::set(&account.id, super::Phase::Failed(AGAIN.into()));
            return Err(AGAIN.into());
        }
        Err((_, _, words)) => return Err(words),
    };
    let fresh = plan(&given, &kept.client, &kept.refresh).ok_or(AGAIN)?;
    state.write().change_cloud(&account.id, |account| account.plan = Some(fresh.clone()));
    account.plan = Some(fresh);
    Ok(())
}

pub fn revoke(plan: &Plan) {
    let Ok(page) = answer(AGENT.get(PAGES).call()) else {
        return;
    };
    let Some(link) = page["revocation_endpoint"].as_str().filter(|link| link.starts_with(&format!("{KEEPER}/"))) else {
        return;
    };
    let form = [("token", plan.refresh.as_str()), ("token_type_hint", "refresh_token"), ("client_id", &plan.client)];
    let _ = AGENT.post(link).send_form(&form);
}
