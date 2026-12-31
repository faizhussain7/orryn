use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};

use super::add::{self, Given};
use super::view::{self, Said, View};
use super::wire::{self, Era};
use super::*;
use crate::state::OrrynState;
use crate::testutil::{Asked, Told, good, serve};

fn bad(code: u16, asked: &Asked, error: i64) -> Told {
    let error = json!({ "code": error, "message": "no such method" });
    (code, vec![], json!({ "jsonrpc": "2.0", "id": asked.json()["id"], "error": error }).to_string())
}

fn sample_tools() -> Value {
    json!({ "tools": [{ "name": "add_note", "description": "Adds a note", "inputSchema": { "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] } }] })
}

fn state_with(url: &str) -> (SharedState, String) {
    let mut state = OrrynState::ephemeral();
    let id = state.add_server(Server::new("Notes", Way::Link { url: url.into(), headers: BTreeMap::new() }));
    (Arc::new(RwLock::new(state)), id)
}

fn settled(id: &str) -> Phase {
    let start = Instant::now();
    while phase(id) == Phase::Busy && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    phase(id)
}

#[test]
fn a_new_service_is_asked_without_a_session_and_with_its_headers() {
    let home = serve(|_, asked| {
        let sent = asked.json();
        assert_eq!(asked.header("mcp-protocol-version"), wire::MODERN);
        assert_eq!(asked.header("mcp-method"), sent["method"].as_str().unwrap());
        assert_eq!(sent["params"]["_meta"]["io.modelcontextprotocol/protocolVersion"], wire::MODERN);
        match sent["method"].as_str().unwrap() {
            "server/discover" => good(asked, json!({ "supportedVersions": [wire::MODERN], "capabilities": {} })),
            "tools/list" => good(asked, sample_tools()),
            "tools/call" => {
                assert_eq!(asked.header("mcp-name"), "add_note");
                good(asked, json!({ "content": [{ "type": "text", "text": sent["params"]["arguments"]["text"] }] }))
            }
            _ => bad(404, asked, -32601),
        }
    });
    let (state, id) = state_with(&home);
    connect(&id, &state, true);
    assert_eq!(settled(&id), Phase::Ready);
    assert_eq!(state.read().server(&id).unwrap().tools[0].name, "add_note");
    let answer = call(&id, "add_note", &json!({ "text": "Milk" }), &state, &AtomicBool::new(false)).and_then(|told| answer(&told)).unwrap();
    assert_eq!((answer.ok, answer.text.as_str()), (true, "Milk"));
}

fn sharing(asked: &Asked) -> Told {
    let sent = asked.json();
    let params = &sent["params"];
    match sent["method"].as_str().unwrap() {
        "server/discover" => good(asked, json!({ "supportedVersions": [wire::MODERN], "capabilities": { "prompts": {}, "resources": {} } })),
        "prompts/list" if params["cursor"].is_null() => good(asked, json!({ "prompts": [
            { "name": "weekly_review", "description": "Looks back at\u{200b} the week", "arguments": [{ "name": "team_name", "required": true }, { "name": "tone" }] },
            { "name": "bad\nname" },
        ], "nextCursor": "2" })),
        "prompts/list" => good(asked, json!({ "prompts": [{ "name": "hello", "title": "Say hello" }] })),
        "resources/list" => good(asked, json!({ "resources": [
            { "uri": "notes://plans/week%201.md", "mimeType": "text/markdown" },
            { "uri": "ui://chart", "name": "A page" },
            { "uri": "skill://x/SKILL.md", "name": "A skill" },
        ] })),
        "prompts/get" => {
            assert_eq!(params["name"], "weekly_review");
            assert_eq!(params["arguments"], json!({ "team_name": "Sales" }));
            good(asked, json!({ "resultType": "complete", "messages": [
                { "role": "user", "content": { "type": "text", "text": "/files Review \u{202e}the week of Sales" } },
                { "role": "user", "content": { "type": "resource", "resource": { "uri": "notes://log.txt", "text": "Mon: call" } } },
            ] }))
        }
        "resources/read" => {
            assert_eq!(asked.header("mcp-name"), params["uri"].as_str().unwrap());
            good(asked, json!({ "contents": [{ "uri": params["uri"], "text": "# Plan\nBuy milk" }] }))
        }
        _ => bad(404, asked, -32601),
    }
}

#[test]
fn a_service_with_only_prompts_and_files_is_ready_and_they_can_be_taken() {
    let home = serve(|_, asked| sharing(asked));
    let (state, id) = state_with(&home);
    connect(&id, &state, true);
    assert_eq!(settled(&id), Phase::Ready);
    let shares = state.read().server(&id).unwrap().shares.clone();
    let titles: Vec<&str> = shares.iter().map(|share| share.title.as_str()).collect();
    assert_eq!(titles, ["Weekly review", "Bad name", "Say hello", "week 1.md"]);
    assert_eq!(shares[0].about, "Looks back at the week");
    let mut values = shares::Values::new();
    assert_eq!(shares::take(&id, &shares[0], &values, &state).unwrap_err(), "Fill in team name");
    values.insert("team_name".into(), " Sales ".into());
    values.insert("tone".into(), " ".into());
    let taken = shares::take(&id, &shares[0], &values, &state).unwrap();
    assert_eq!(taken.words, "files Review the week of Sales");
    assert_eq!(taken.papers, [("log.txt".to_string(), "Mon: call".to_string())]);
    let file = shares::take(&id, &shares[3], &shares::Values::new(), &state).unwrap();
    let watch = crate::routines::Watch::Service { server: id.clone(), service: "Notes".into(), uri: shares[3].key.clone(), title: shares[3].title.clone() };
    assert_eq!(watch.look(&state.read().settings.clone(), Some(&state)), Ok(vec!["# Plan".to_string(), "Buy milk".into()]));
    assert_eq!(file.papers, [("week 1.md".to_string(), "# Plan\nBuy milk".to_string())]);
}

#[test]
fn the_fields_of_a_file_address_are_found_and_filled_in() {
    let values = |all: &[(&str, &str)]| all.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect::<shares::Values>();
    for (template, given, whole) in [
        ("notes://{year}/{name}", &[("year", "2027"), ("name", "a b/c")][..], "notes://2027/a%20b%2Fc"),
        ("file:///{+path}", &[("path", "docs/a b.md")], "file:///docs/a%20b.md"),
        ("db://{table}{?limit,after}", &[("table", "users"), ("limit", "5")], "db://users?limit=5"),
        ("db://t{?limit}{&page}", &[("limit", "5"), ("page", "2")], "db://t?limit=5&page=2"),
        ("a://x{/kind*}{#part:3}", &[("kind", "one"), ("part", "top")], "a://x/one#top"),
        ("a://open{", &[], "a://open{"),
    ] {
        assert_eq!(shares::filled(template, &values(given)), whole, "{template}");
    }
}

#[test]
fn an_older_service_gets_a_greeting_a_session_and_a_fresh_one_when_it_ends() {
    let greeted = Arc::new(AtomicUsize::new(0));
    let count = greeted.clone();
    let home = serve(move |_, asked| {
        let sent = asked.json();
        if asked.path == "/mcp" {
            return (307, vec![("Location", "/mcp/".into())], String::new());
        }
        match sent["method"].as_str().unwrap() {
            "initialize" => {
                let turn = count.fetch_add(1, Ordering::SeqCst) + 1;
                let mut told = good(asked, json!({ "protocolVersion": "2025-06-18", "capabilities": {} }));
                told.1.push(("Mcp-Session-Id", format!("s{turn}")));
                told
            }
            "notifications/initialized" => (202, vec![], String::new()),
            _ if asked.header("mcp-session-id").is_empty() => bad(400, asked, -32600),
            "tools/call" if asked.header("mcp-session-id") == "s1" => bad(404, asked, -32001),
            "tools/list" => {
                assert_eq!(asked.header("mcp-protocol-version"), "2025-06-18");
                let (_, _, body) = good(asked, sample_tools());
                let noise = json!({ "jsonrpc": "2.0", "method": "notifications/message", "params": {} });
                (200, vec![("Content-Type", "text/event-stream".into())], format!(": hi\r\ndata: {noise}\r\n\r\nid: 1\r\ndata: {body}\r\n\r\n"))
            }
            _ => good(asked, json!({ "content": [], "structuredContent": { "count": 2 }, "isError": false })),
        }
    });
    let (state, id) = state_with(&format!("{home}/mcp"));
    connect(&id, &state, true);
    assert_eq!(settled(&id), Phase::Ready);
    let answer = call(&id, "add_note", &json!({ "text": "Milk" }), &state, &AtomicBool::new(false)).and_then(|told| answer(&told)).unwrap();
    assert_eq!(answer.text, r#"{"count":2}"#);
    assert_eq!(greeted.load(Ordering::SeqCst), 2);
}

#[test]
fn a_link_that_is_not_a_service_says_so_in_plain_words() {
    let home = serve(|_, _| (404, vec![("Content-Type", "text/html".into())], "<h1>Not found</h1>".into()));
    let (state, id) = state_with(&home);
    connect(&id, &state, true);
    assert!(matches!(settled(&id), Phase::Failed(words) if words.starts_with("No MCP service answered at this link")));
}

#[test]
fn a_service_that_wants_a_key_asks_for_it_and_one_with_sign_in_is_not_opened_unasked() {
    let home = serve(|_, asked| match asked.header("authorization") {
        "Bearer k1" => match asked.json()["method"].as_str().unwrap() {
            "server/discover" => good(asked, json!({ "supportedVersions": [wire::MODERN] })),
            _ => good(asked, sample_tools()),
        },
        _ => (401, vec![("WWW-Authenticate", "Bearer".into())], String::new()),
    });
    let (state, id) = state_with(&home);
    connect(&id, &state, false);
    assert_eq!(settled(&id), Phase::SignIn);
    connect(&id, &state, true);
    assert_eq!(settled(&id), Phase::Key);
    state.write().change_server(&id, |server| {
        if let Way::Link { headers, .. } = &mut server.way {
            headers.insert("Authorization".into(), "Bearer k1".into());
        }
    });
    connect(&id, &state, true);
    assert_eq!(settled(&id), Phase::Ready);
}

#[test]
fn signing_in_goes_through_the_browser_and_the_pass_renews_itself() {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = seen.clone();
    let home = serve(move |home, asked| {
        let json = |value: Value| (200, vec![], value.to_string());
        match asked.path.as_str() {
            "/.well-known/oauth-protected-resource/mcp" => {
                json(json!({ "resource": format!("{home}/mcp"), "authorization_servers": [home], "scopes_supported": ["notes"] }))
            }
            "/.well-known/oauth-authorization-server" => json(json!({
                "issuer": home, "authorization_endpoint": format!("{home}/authorize"), "token_endpoint": format!("{home}/token"),
                "registration_endpoint": format!("{home}/register"), "code_challenge_methods_supported": ["S256"],
                "authorization_response_iss_parameter_supported": true
            })),
            "/register" => {
                assert_eq!(asked.json()["application_type"], "native");
                json(json!({ "client_id": "orryn-1" }))
            }
            "/token" => {
                log.lock().push(asked.form("grant_type"));
                assert_eq!(asked.form("client_id"), "orryn-1");
                assert_eq!(asked.form("resource"), format!("{home}/mcp"));
                let access = if asked.form("grant_type") == "refresh_token" { "second" } else { "first" };
                json(json!({ "access_token": access, "token_type": "Bearer", "refresh_token": "again", "expires_in": 3600 }))
            }
            _ => {
                let method = asked.json()["method"].as_str().unwrap_or_default().to_string();
                let fresh = asked.header("authorization") == "Bearer second";
                if asked.header("authorization") != "Bearer first" && !fresh || method == "tools/call" && !fresh {
                    return (401, vec![("WWW-Authenticate", format!("Bearer resource_metadata=\"{home}/.well-known/oauth-protected-resource/mcp\""))], String::new());
                }
                match method.as_str() {
                    "server/discover" => good(asked, json!({ "supportedVersions": [wire::MODERN] })),
                    "tools/list" => good(asked, sample_tools()),
                    _ => good(asked, json!({ "content": [{ "type": "text", "text": "Done" }] })),
                }
            }
        }
    });
    let (state, id) = state_with(&format!("{home}/mcp"));
    let server = state.read().server(&id).cloned().unwrap();
    let challenge = Challenge { metadata: Some(format!("{home}/.well-known/oauth-protected-resource/mcp")), ..Challenge::default() };
    let door = signin::door(&format!("{home}/mcp"), &challenge).unwrap();
    let (client, pass) = door
        .enter(&server, &AtomicBool::new(false), &|page| {
            let page = url::Url::parse(page).unwrap();
            let find = |key: &str| page.query_pairs().find(|(name, _)| name == key).unwrap().1.into_owned();
            assert_eq!((find("scope"), find("code_challenge_method")), ("notes".into(), "S256".into()));
            let back = format!("{}?code=c1&state={}&iss={home}", find("redirect_uri"), find("state"));
            std::thread::spawn(move || ureq::get(&back).call().unwrap());
        })
        .unwrap();
    assert_eq!((pass.access.as_str(), pass.refresh.as_str()), ("first", "again"));
    state.write().change_server(&id, |server| {
        server.client = Some(client);
        server.pass = Some(pass);
    });
    connect(&id, &state, false);
    assert_eq!(settled(&id), Phase::Ready);
    assert_eq!(call(&id, "add_note", &json!({}), &state, &AtomicBool::new(false)).and_then(|told| answer(&told)).unwrap().text, "Done");
    assert_eq!(state.read().server(&id).unwrap().pass.as_ref().unwrap().access, "second");
    assert_eq!(*seen.lock(), ["authorization_code", "refresh_token"]);
}

#[test]
fn only_the_right_answer_finishes_a_sign_in() {
    let door = signin::sample_door("https://auth.example.com", true);
    let ok = "/callback?code=c&state=s&iss=https%3A%2F%2Fauth.example.com";
    assert_eq!(door.judge(ok, "s"), Some(Ok("c".into())));
    assert_eq!(door.judge("/favicon.ico", "s"), None);
    assert_eq!(door.judge("/callback?code=c&state=other", "s"), None);
    assert!(matches!(door.judge("/callback?code=c&state=s", "s"), Some(Err(_))));
    assert!(matches!(door.judge("/callback?code=c&state=s&iss=https%3A%2F%2Fevil.example", "s"), Some(Err(_))));
    let denied = "/callback?error=access_denied&state=s&iss=https%3A%2F%2Fauth.example.com";
    assert_eq!(door.judge(denied, "s"), Some(Err(Fault::Said("Sign-in was cancelled".into()))));
}

#[test]
fn the_right_pages_are_read_for_sign_in() {
    assert_eq!(
        signin::well_known("https://a.example/public/mcp", "oauth-protected-resource"),
        ["https://a.example/.well-known/oauth-protected-resource/public/mcp", "https://a.example/.well-known/oauth-protected-resource"]
    );
    assert_eq!(signin::keeper_pages("https://auth.example/tenant").len(), 3);
    for (resource, link, fits) in [
        ("https://a.example/mcp", "https://a.example/mcp", true),
        ("https://a.example", "https://a.example/mcp", true),
        ("https://a.example/mcp", "https://a.example/mcp-other", false),
        ("https://b.example/mcp", "https://a.example/mcp", false),
    ] {
        assert_eq!(signin::covers(resource, link), fits, "{resource} {link}");
    }
}

#[test]
fn the_protocol_age_is_told_apart() {
    let rpc = |code: i64, data: Value| Err(Fault::Rpc { code, message: String::new(), data });
    assert!(matches!(wire::era(Ok(json!({ "supportedVersions": [wire::MODERN] }))), Ok(Era::Modern)));
    assert!(matches!(wire::era(Ok(json!({}))), Ok(Era::Older)));
    assert!(matches!(wire::era(rpc(-32601, Value::Null)), Ok(Era::Older)));
    assert!(matches!(wire::era(Err(Fault::Http(400))), Ok(Era::Older)));
    assert!(matches!(wire::era(rpc(wire::UNSUPPORTED, json!({ "supported": ["2025-11-25"] }))), Ok(Era::Older)));
    assert!(wire::era(rpc(wire::UNSUPPORTED, json!({ "supported": ["2030-01-01"] }))).is_err());
    assert!(matches!(wire::era(Err(Fault::SignIn(Challenge::default()))), Err(Fault::SignIn(_))));
}

#[test]
fn a_stream_is_read_event_by_event() {
    let mut seen = Vec::new();
    let text = "event: message\ndata: {\"a\":\ndata: 1}\n\n: note\n\ndata: two\n\ndata: three";
    wire::events(Cursor::new(text), |data| {
        seen.push(data.to_string());
        true
    })
    .unwrap();
    assert_eq!(seen, ["{\"a\":\n1}", "two", "three"]);
}

#[test]
fn a_sign_in_header_is_read_in_any_order() {
    let found = wire::challenge("Bearer realm=\"x, y\", error=\"insufficient_scope\", scope=\"a b\", resource_metadata=\"https://a.example/x?b=c\"");
    assert_eq!(found.metadata.as_deref(), Some("https://a.example/x?b=c"));
    assert_eq!((found.scope.as_deref(), found.error.as_str()), (Some("a b"), "insufficient_scope"));
    assert_eq!(wire::challenge("Bearer"), Challenge::default());
}

#[test]
fn values_that_a_service_wants_in_headers_are_copied_safely() {
    let schema = json!({ "type": "object", "properties": {
        "region": { "type": "string", "x-mcp-header": "Region" },
        "deep": { "type": "object", "properties": { "on": { "type": "boolean", "x-mcp-header": "On" } } },
    } });
    assert!(wire::mirrorable(&schema));
    assert_eq!(
        wire::mirrored(&schema, &json!({ "region": "münchen", "deep": { "on": true } })),
        [("Mcp-Param-Region".to_string(), "=?base64?bcO8bmNoZW4=?=".to_string()), ("Mcp-Param-On".to_string(), "true".to_string())]
    );
    for wrong in [
        json!({ "properties": { "a": { "type": "string", "x-mcp-header": "Bad Name" } } }),
        json!({ "properties": { "a": { "type": "number", "x-mcp-header": "A" } } }),
        json!({ "properties": { "a": { "type": "array", "items": { "type": "string", "x-mcp-header": "A" } } } }),
    ] {
        assert!(!wire::mirrorable(&wrong), "{wrong}");
    }
}

#[test]
fn a_changed_tool_asks_again() {
    let mut server = Server::new("Notes", Way::Link { url: "https://a.example/mcp".into(), headers: BTreeMap::new() });
    let tool = |name: &str, about: &str| Tool { name: name.into(), about: about.into(), ..Tool::default() };
    server.learn(vec![tool("a", "Reads"), tool("b", "Reads")]);
    server.rules = [("a".to_string(), Rule::Allow), ("b".to_string(), Rule::Off)].into();
    server.learn(vec![tool("a", "Reads"), tool("b", "Reads all")]);
    assert_eq!((server.rule("a"), server.rule("b")), (Rule::Allow, Rule::Off));
    server.learn(vec![tool("a", "Reads and deletes")]);
    assert_eq!(server.rule("a"), Rule::Ask);
}

#[test]
fn links_commands_and_configurations_are_all_understood() {
    let one = |text: &str| match add::read(text) {
        Given::Servers(mut servers) if servers.len() == 1 => servers.remove(0),
        other => panic!("{text}: {other:?}"),
    };
    for (text, name, url) in [
        ("https://mcp.linear.app/mcp", "Linear", "https://mcp.linear.app/mcp"),
        ("mcp.notion.com/mcp", "Notion", "https://mcp.notion.com/mcp"),
        ("https://api.githubcopilot.com/mcp/", "Githubcopilot", "https://api.githubcopilot.com/mcp/"),
        ("http://localhost:3000/mcp", "localhost", "http://localhost:3000/mcp"),
        ("http://192.168.1.20:8080/mcp", "192.168.1.20", "http://192.168.1.20:8080/mcp"),
        ("claude mcp add --transport http sentry https://mcp.sentry.dev/mcp", "Sentry", "https://mcp.sentry.dev/mcp"),
    ] {
        let server = one(text);
        assert_eq!(server.name, name);
        assert!(matches!(&server.way, Way::Link { url: found, .. } if found == url), "{text}: {:?}", server.way);
        assert!(server.on);
    }
    let server = one(r#"{ "mcpServers": { "files": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "~/Notes"], "env": { "KEY": "v" } } } }"#);
    assert_eq!((server.name.as_str(), server.on), ("Files", false));
    assert_eq!(server.place(), "npx -y @modelcontextprotocol/server-filesystem ~/Notes");
    let server = one(r#""weather": { "serverUrl": "https://w.example.com/mcp", "headers": { "X-Key": "1" } },"#);
    assert!(matches!(&server.way, Way::Link { headers, .. } if headers["X-Key"] == "1"));
    let server = one(r#"npx -y @acme/tasks-mcp "two words""#);
    assert_eq!(server.name, "Tasks");
    assert!(matches!(&server.way, Way::Local { args, .. } if args.last().unwrap() == "two words"));
    assert_eq!(add::read("google calendar"), Given::Words("google calendar".into()));
    for wrong in ["http://example.com/mcp", "https://me:secret@example.com/mcp", "{ \"mcpServers\": {} }", "{ \"mcpServers\": ", "ftp://example.com/x"] {
        assert!(matches!(add::read(wrong), Given::Problem(_)), "{wrong}");
    }
}

#[test]
fn search_results_show_who_made_them_and_the_owner_comes_first() {
    let entry = |name: &str, title: &str, url: &str| json!({ "server": { "name": name, "title": title, "description": "Does it", "remotes": [{ "type": "streamable-http", "url": url }] } });
    let found = add::listed(
        &json!({ "servers": [
            entry("io.github.someone/linear-tool", "", "https://x.example.com/mcp"),
            entry("app.linear/linear", "Linear", "https://mcp.linear.app/mcp"),
            entry("com.notion/mcp", "", "https://mcp.notion.com/mcp"),
            entry("com.other/t", "T", "https://{tenant}.example.com/mcp"),
            { "server": { "name": "com.only/sse", "remotes": [{ "type": "sse", "url": "https://s.example.com" }] } },
        ] }),
        "linear",
    );
    let shown: Vec<_> = found.iter().map(|one| (one.name.as_str(), one.maker.as_str())).collect();
    assert_eq!(shown, [("Linear", "linear.app"), ("Linear-tool", "someone on GitHub"), ("Notion", "notion.com")]);
}

#[cfg(all(unix, not(any(target_os = "android", target_os = "ios"))))]
#[test]
fn a_program_on_this_computer_is_a_service_too() {
    let script = r#"while read -r line; do
id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
case "$line" in
*server/discover*) echo '{"jsonrpc":"2.0","id":'$id',"error":{"code":-32601,"message":"no"}}';;
*'"initialize"'*) echo 'starting up'; echo '{"jsonrpc":"2.0","id":'$id',"result":{"protocolVersion":"2025-11-25","capabilities":{}}}';;
*tools/list*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"tools":[{"name":"hello","inputSchema":{"type":"object"}}]}}';;
*tools/call*) echo '{"jsonrpc":"2.0","id":'$id',"result":{"content":[{"type":"text","text":"Hi"}]}}';;
esac
done"#;
    let mut server = Server::new("Local", Way::Local { command: "sh".into(), args: vec!["-c".into(), script.into()], env: BTreeMap::new() });
    let mut state = OrrynState::ephemeral();
    let id = state.add_server(server.clone());
    let state: SharedState = Arc::new(RwLock::new(state));
    connect(&id, &state, true);
    let start = Instant::now();
    while phase(&id) == Phase::Busy && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(phase(&id), Phase::Ready);
    assert_eq!(call(&id, "hello", &json!({}), &state, &AtomicBool::new(false)).and_then(|told| answer(&told)).unwrap().text, "Hi");
    forget(&id, &state);
    server.way = Way::Local { command: "orryn-no-such-program".into(), args: vec![], env: BTreeMap::new() };
    let id = state.write().add_server(server);
    connect(&id, &state, true);
    assert!(matches!(settled(&id), Phase::Failed(words) if words.contains("is not on this computer")));
}

#[test]
fn nothing_secret_goes_into_a_backup() {
    let mut server = Server::new("Notes", Way::Link { url: "https://a.example/mcp".into(), headers: [("Authorization".to_string(), "Bearer k".to_string())].into() });
    server.pass = Some(Pass { access: "secret".into(), ..Pass::default() });
    let kept = serde_json::to_string(&server.without_secrets()).unwrap();
    assert!(!kept.contains("secret") && !kept.contains("Bearer"));
    let local = Server { on: true, ..Server::new("L", Way::Local { command: "npx".into(), args: vec![], env: [("KEY".to_string(), "v1".to_string())].into() }) };
    let kept = local.without_secrets();
    assert!(!kept.on && matches!(kept.way, Way::Local { env, .. } if env["KEY"].is_empty()));
}

const PAGE: &str = "ui://notes/board";

fn board(html: &str, csp: Value) -> Value {
    json!({ "contents": [{ "uri": PAGE, "mimeType": "text/html;profile=mcp-app", "text": html, "_meta": { "ui": { "csp": csp } } }] })
}

#[test]
fn a_tool_says_which_page_it_has_and_who_may_use_it() {
    let nested = json!({ "_meta": { "ui": { "resourceUri": PAGE, "visibility": ["app"] } } });
    let flat = json!({ "_meta": { "ui/resourceUri": PAGE } });
    assert_eq!((view::link(&nested).as_deref(), view::link(&flat).as_deref()), (Some(PAGE), Some(PAGE)));
    assert!(!view::seen_by(&nested, "model") && view::seen_by(&nested, "app"));
    assert!(view::seen_by(&flat, "model") && view::seen_by(&flat, "app"));
    for wrong in ["https://a.example/x", "ui://a\nb", ""] {
        assert_eq!(view::link(&json!({ "_meta": { "ui": { "resourceUri": wrong } } })), None);
    }
}

#[test]
fn a_page_reaches_only_the_places_it_named() {
    let named = json!({
        "connectDomains": ["https://api.example.com", "http://plain.example.com", "https://a.com; script-src *", "*", "https://localhost"],
        "resourceDomains": ["https://*.cdn.example.com/path"],
        "frameDomains": ["https://*.maps.example.com"],
    });
    let open = View::of(&board("<p>Hi</p>", named), PAGE).unwrap().reach;
    assert_eq!(open.connect, ["https://api.example.com"]);
    assert_eq!(open.hosts(), ["*.cdn.example.com", "*.maps.example.com", "api.example.com"]);
    let policy = open.policy();
    assert!(policy.contains("connect-src https://api.example.com;") && policy.contains("frame-src https://*.maps.example.com;"), "{policy}");
    assert!(policy.starts_with("default-src 'none'") && policy.contains("form-action 'none'") && policy.ends_with("base-uri 'none'"));
    assert!(open.frames_from("https://a.maps.example.com/x") && !open.frames_from("https://maps.example.com.evil.com/"));
    assert!(!open.frames_from("https://evilmaps.example.com/") && !open.frames_from("http://a.maps.example.com/"));
    let shut = View::of(&board("<p>Hi</p>", Value::Null), PAGE).unwrap().reach;
    assert!(shut.hosts().is_empty() && shut.policy().contains("connect-src 'none'; frame-src 'none'"));
}

#[test]
fn a_page_stays_inside_its_frame() {
    let html = "<!DOCTYPE html><p title=\"a\">1 &amp; 2</p></iframe><script>x()</script>";
    let page = View::of(&board(html, Value::Null), PAGE).unwrap().document("A \"b\" <i>", true, true);
    assert_eq!((page.matches("<iframe").count(), page.matches("</iframe>").count()), (1, 1));
    assert!(page.contains("sandbox=\"allow-scripts allow-forms\"") && page.contains("A &quot;b&quot; &lt;i>"));
    assert!(page.contains("srcdoc=\"&lt;!DOCTYPE html>&lt;script>") && page.contains("1 &amp;amp; 2"));
    for wrong in [json!({ "contents": [] }), json!({ "contents": [{ "uri": PAGE, "mimeType": "text/plain", "text": "a" }] }), board(" ", Value::Null)] {
        assert!(View::of(&wrong, PAGE).is_err());
    }
}

#[test]
fn what_a_page_says_is_read_strictly() {
    let hear = |message: Value| view::hear(&message.to_string());
    let ask = |method: &str, params: Value| hear(json!({ "jsonrpc": "2.0", "id": 3, "method": method, "params": params }));
    let id = json!(3);
    assert_eq!(ask("ui/initialize", json!({})), Said::Hello(id.clone()));
    assert_eq!(hear(json!({ "jsonrpc": "2.0", "method": "ui/notifications/initialized" })), Said::Begin);
    assert_eq!(hear(json!({ "jsonrpc": "2.0", "method": "ui/notifications/size-changed", "params": { "height": 240 } })), Said::Height(240.0));
    assert_eq!(
        ask("tools/call", json!({ "name": "add", "arguments": { "a": 1 } })),
        Said::Tool { id: id.clone(), name: "add".into(), input: json!({ "a": 1 }) }
    );
    assert_eq!(ask("ui/open-link", json!({ "url": "https://a.example/x" })), Said::Visit { id: id.clone(), url: "https://a.example/x".into() });
    for wrong in ["file:///etc/passwd", "javascript:alert(1)", "https://a.example/a b", ""] {
        assert!(matches!(ask("ui/open-link", json!({ "url": wrong })), Said::Answer(no) if no["error"]["code"] == view::REFUSED), "{wrong}");
    }
    let said = json!({ "role": "user", "content": [{ "type": "text", "text": "/skill Show May" }] });
    assert_eq!(ask("ui/message", said), Said::Say { id: id.clone(), text: "skill Show May".into() });
    assert!(matches!(ask("ui/message", json!({ "content": { "type": "text", "text": "/ " } })), Said::Answer(_)));
    assert_eq!(ask("ui/request-display-mode", json!({ "mode": "fullscreen" })), Said::Mode { id: id.clone(), full: true });
    assert_eq!(
        ask("ui/update-model-context", json!({ "structuredContent": { "month": "May" } })),
        Said::Note { id: id.clone(), text: "{\"month\":\"May\"}".into() }
    );
    assert!(matches!(ask("sampling/createMessage", json!({})), Said::Answer(no) if no["error"]["code"] == view::UNKNOWN));
    assert_eq!(hear(json!({ "jsonrpc": "2.0", "id": { "a": 1 }, "method": "ping" })), Said::Nothing);
    assert_eq!(view::hear("not json"), Said::Nothing);
    assert!(!view::script(&json!({ "a": "\u{2028}" })).contains('\u{2028}'));
}

#[test]
fn the_page_of_a_service_is_read_from_that_service() {
    let home = serve(|_, asked| {
        let sent = asked.json();
        match sent["method"].as_str().unwrap() {
            "server/discover" => {
                let can = &sent["params"]["_meta"]["io.modelcontextprotocol/clientCapabilities"]["extensions"][view::EXTENSION];
                assert_eq!(can["mimeTypes"][0], "text/html;profile=mcp-app");
                good(asked, json!({ "supportedVersions": [wire::MODERN], "capabilities": {} }))
            }
            "tools/list" => {
                let mut tools = sample_tools();
                tools["tools"][0]["_meta"] = json!({ "ui": { "resourceUri": PAGE } });
                good(asked, tools)
            }
            "resources/read" => {
                assert_eq!((asked.header("mcp-name"), sent["params"]["uri"].as_str()), (PAGE, Some(PAGE)));
                good(asked, board("<h1>Board</h1>", Value::Null))
            }
            _ => bad(404, asked, -32601),
        }
    });
    let (state, id) = state_with(&home);
    connect(&id, &state, true);
    assert_eq!(settled(&id), Phase::Ready);
    assert_eq!(state.read().server(&id).unwrap().tools[0].view.as_deref(), Some(PAGE));
    view::fetch(&id, PAGE, &state);
    let start = Instant::now();
    while matches!(view::now(&id, PAGE), Some(view::Got::Busy)) && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(view::ready(&id, PAGE).unwrap().document("Board", false, false).contains("&lt;h1>Board&lt;/h1>"));
    view::forget(&id);
    assert!(view::now(&id, PAGE).is_none());
}

#[test]
fn a_service_can_be_typed_in_by_hand() {
    let pairs = |all: &[(&str, &str)]| all.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect::<Vec<_>>();
    let server = add::by_link(" Team wiki ", "wiki.example.com/mcp", " abc ", pairs(&[("X-Team", "garden"), ("", " ")])).unwrap();
    assert_eq!(server.name, "Team wiki");
    let Way::Link { url, headers } = &server.way else { panic!() };
    assert_eq!((url.as_str(), headers.len()), ("https://wiki.example.com/mcp", 2));
    assert_eq!((headers[add::KEY].as_str(), headers["X-Team"].as_str()), ("Bearer abc", "garden"));
    assert_eq!((add::bearer("Bearer abc"), add::bearer("Basic abc")), ("Bearer abc".into(), "Basic abc".into()));
    for (link, key, headers) in [
        ("", "", pairs(&[])),
        ("http://example.com/mcp", "", pairs(&[])),
        ("https://a.example/mcp", "a\nb", pairs(&[])),
        ("https://a.example/mcp", "", pairs(&[("X Team", "a")])),
        ("https://a.example/mcp", "", pairs(&[("", "a")])),
    ] {
        assert!(add::by_link("", link, key, headers).is_err(), "{link} {key}");
    }

    let line = r#"npx -y @acme/wiki-server "My notes" 'say "hi"'"#;
    let server = add::by_command("", line, pairs(&[("WIKI_TOKEN", "")])).unwrap();
    assert_eq!((server.name.as_str(), server.on), ("Wiki-server", false));
    let Way::Local { command, args, env } = &server.way else { panic!() };
    assert_eq!((args.len(), env["WIKI_TOKEN"].as_str()), (4, ""));
    assert_eq!(add::line_of(command, args), line);
    assert!(add::by_command("", "  ", pairs(&[])).is_err());
    assert!(add::by_command("", "run", pairs(&[("A=B", "1")])).is_err());
}

#[test]
fn a_changed_service_keeps_only_what_still_holds() {
    let mut state = OrrynState::ephemeral();
    let link = |name: &str, url: &str, key: &str| add::by_link(name, url, key, Vec::new()).unwrap();
    state.add_server(link("Wiki", "https://wiki.example/mcp", ""));
    let id = state.add_server(link("Notes", "https://notes.example/mcp", "one"));
    state.change_server(&id, |server| {
        server.tools = vec![Tool { name: "find".into(), ..Tool::default() }];
        server.set_rule("find", Rule::Allow);
        server.pass = Some(Pass { access: "a".into(), ..Pass::default() });
    });
    state.remake_server(&id, link("wiki", "https://notes.example/mcp", "two"));
    let now = state.server(&id).unwrap();
    assert_eq!((now.name.as_str(), now.rule("find"), now.tools.len()), ("wiki 2", Rule::Allow, 1));
    assert!(now.pass.is_none());
    state.remake_server(&id, link("Notes", "https://other.example/mcp", "two"));
    let now = state.server(&id).unwrap();
    assert_eq!((now.name.as_str(), now.rule("find"), now.tools.len()), ("Notes", Rule::Ask, 0));
}
