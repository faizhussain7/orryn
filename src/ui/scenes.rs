
use std::sync::Arc;

use super::glimpse::Seen;
use super::settings::Page;
use super::{App, Sheet, Tab};
use crate::agent::{AgentStep, StepKind};
use crate::chat::Message;
use crate::cloud::{Account, Cost, Limits, Model, Plan, Service};
use crate::compare::{Side, Stage};
use crate::files::{Line, Mark};
use crate::genui::{ChartBar, ChecklistItem, MetricItem, UiBlock};
use crate::link::Device;
use crate::link::find::Found;
use crate::link::meet::Stage as Meeting;
use crate::models::{ModelStatus, RepoFacts};
use crate::nudges::Nudge;
use crate::screen::show;

type Scene = (&'static str, fn(&mut App));

pub const SCENES: &[Scene] = &[
    ("welcome", |_| {}),
    ("home", home),
    ("input-more", |app| {
        home(app);
        services(app);
        skills(app);
        app.extras.open = true;
    }),
    ("input-light", |app| {
        home(app);
        services(app);
        skills(app);
        app.extras.open = true;
        bright(app);
    }),
    ("input-slash", |app| {
        conversation(app);
        services(app);
        skills(app);
        routines(app);
        app.composer = rune::TextEdit::new("/");
        app.composer.focused = true;
    }),
    ("input-files", |app| {
        conversation(app);
        services(app);
        app.composer = rune::TextEdit::new("Compare it with @");
        app.composer.focused = true;
    }),
    ("shares", |app| {
        conversation(app);
        services(app);
        app.sheet = Some(Sheet::Shares);
    }),
    ("share-fill", |app| {
        conversation(app);
        services(app);
        super::shares::sample(app, "notion", "weekly_review");
    }),
    ("input-set", |app| {
        conversation(app);
        app.chat.attachment = Some(("lease.pdf".into(), "A lease".into()));
        let settings = &mut app.state.write().settings;
        settings.web_search = true;
        settings.access = crate::access::Access::Run;
    }),
    ("home-light", |app| {
        home(app);
        bright(app);
    }),
    ("home-setup", sample_model),
    ("home-first", |_| {}),
    ("home-me", |app| {
        personal(app);
        home(app);
    }),
    ("home-again", |app| {
        home(app);
        shelf(app);
    }),
    ("home-again-light", |app| {
        home(app);
        shelf(app);
        bright(app);
    }),
    ("nudge", |app| reminder(app, Nudge::Personalize)),
    ("nudge-light", |app| {
        reminder(app, Nudge::Backup);
        bright(app);
    }),
    ("nudge-cloud", |app| reminder(app, Nudge::Cloud)),
    ("home-ahead", ahead),
    ("home-ahead-light", |app| {
        ahead(app);
        bright(app);
    }),
    ("home-largest", |app| {
        home(app);
        shelf(app);
        app.state.write().settings.size = 140;
    }),
    ("chats", |app| {
        conversation(app);
        shelf(app);
        app.sheet = Some(Sheet::History);
    }),
    ("chat-options", |app| {
        conversation(app);
        shelf(app);
        app.open_options("2");
    }),
    ("project", |app| {
        conversation(app);
        shelf(app);
        work(app);
        app.open_project("Work");
    }),
    ("project-empty", |app| {
        conversation(app);
        shelf(app);
        app.open_project("Travel");
    }),
    ("project-new", |app| {
        conversation(app);
        shelf(app);
        app.open_project("");
    }),
    ("project-home", |app| {
        home(app);
        shelf(app);
        work(app);
        app.chat.project = Some("Work".into());
    }),
    ("chat-edit", |app| {
        versions(app);
        app.editing = Some(1);
        app.rewriting = rune::TextEdit::new("How is my device doing, and what should I do next week?");
    }),
    ("chat-versions", versions),
    ("chat-branch", parted),
    ("chat-lesson", lesson),
    ("chat-app", service_page),
    ("chat-largest", |app| {
        conversation(app);
        app.state.write().settings.size = 140;
    }),
    ("home-timer", |app| {
        home(app);
        let length = std::time::Duration::from_secs(600);
        app.timers.start("voice-1", "Tea", length, crate::timers::now());
    }),
    ("notes-start", |app| {
        home(app);
        app.sheet = Some(Sheet::Notes);
    }),
    ("notes", |app| {
        home(app);
        app.sample_notes(crate::notes::Stage::Listening);
        app.sheet = Some(Sheet::Notes);
    }),
    ("notes-strip", |app| {
        conversation(app);
        app.sample_notes(crate::notes::Stage::Listening);
    }),
    ("translate", |app| {
        home(app);
        app.sheet = Some(Sheet::Translate);
    }),
    ("voice-pair", |app| {
        talk(app, crate::voice::Stage::Listening);
        app.voice.said.clear();
        app.voice.pair = Some(("en".into(), "es".into()));
    }),
    ("panel-pair", |app| {
        float(app, crate::voice::Stage::Speaking);
        app.voice.pair = Some(("en".into(), "es".into()));
    }),
    ("panel-fills", |app| {
        float(app, crate::voice::Stage::Speaking);
        app.voice.fills = true;
    }),
    ("set-routines", |app| {
        routines(app);
        setting(app, Page::Routines);
    }),
    ("set-routine-new", |app| {
        setting(app, Page::Routines);
        app.draft = Some(super::settings::Draft::sample());
    }),
    ("set-routine-change", |app| {
        use crate::routines::{Routine, Start, Watch};

        clouds(app);
        setting(app, Page::Routines);
        let start = Start::Change(Watch::Page("https://example.com/jobs".into()));
        app.draft = Some(super::settings::Draft::new(&Routine::new("New jobs", "Tell me which of these suit me", start)));
    }),
    ("set-cloud", |app| setting(app, Page::Cloud)),
    ("set-cloud-key", |app| {
        setting(app, Page::Cloud);
        app.clouds.open = Some(crate::cloud::door(Service::Gemini));
    }),
    ("set-cloud-door", |app| {
        setting(app, Page::Cloud);
        app.clouds.open = Some(crate::cloud::door(Service::ChatGpt));
    }),
    ("set-cloud-sign-in", |app| {
        setting(app, Page::Cloud);
        crate::cloud::set(&crate::cloud::door(Service::ChatGpt), crate::cloud::Phase::Browser("https://example.com".into()));
        app.clouds.open = Some(crate::cloud::door(Service::ChatGpt));
    }),
    ("set-cloud-open", |app| {
        clouds(app);
        setting(app, Page::Cloud);
        app.clouds.open = Some("router".into());
    }),
    ("set-cloud-think", |app| {
        clouds(app);
        {
            let mut state = app.state.write();
            state.settings.active_model = Some(crate::cloud::model_id("claude", "opus"));
            state.sync_engine_label();
        }
        setting(app, Page::Cloud);
    }),
    ("set-cloud-plan", |app| {
        clouds(app);
        setting(app, Page::Cloud);
        app.clouds.open = Some("plan".into());
        app.clouds.welcome = true;
    }),
    ("set-personalize", |app| {
        personal(app);
        setting(app, Page::Personalize);
    }),
    ("set-personalize-light", |app| {
        personal(app);
        setting(app, Page::Personalize);
        bright(app);
    }),
    ("set-person", |app| {
        personal(app);
        setting(app, Page::Personalize);
        let omar = app.state.read().personal.people[0].clone();
        app.personal.person = Some(super::settings::PersonForm::of(&omar));
        app.personal.link = Some(super::settings::LinkForm::typed("https://github.com/sarakhan"));
    }),
    ("photo-open", |app| {
        personal(app);
        setting(app, Page::Personalize);
        app.viewer = Some(super::viewer::Viewer::of_face(sunset("Sara Khan")));
    }),
    ("set-personalize-none", |app| setting(app, Page::Personalize)),
    ("set-paper-new", |app| {
        personal(app);
        setting(app, Page::Personalize);
        let scan = crate::personal::scan::Scan {
            sort: Some(crate::personal::Sort::Licence),
            name: "SARA KHAN".into(),
            number: "D 0000 111".into(),
            expires: chrono::NaiveDate::from_ymd_opt(2031, 3, 14),
            unsure: false,
        };
        let copy = crate::personal::Copy::new("licence-front.jpg", Default::default());
        app.personal.paper.get_or_insert_default().take(crate::personal::intake::Taken { copy, scan }, None);
    }),
    ("set-paper-reading", |app| {
        setting(app, Page::Personalize);
        app.personal.reading = true;
    }),
    ("paper-open", |app| {
        personal(app);
        setting(app, Page::Personalize);
        app.viewer = Some(super::viewer::Viewer::of_paper(vec![sunset("Passport")], "pass".into()));
    }),
    ("set-devices", |app| {
        devices(app);
        setting(app, Page::Devices);
        app.devices.open = Some("desk".into());
    }),
    ("set-devices-phone", |app| {
        devices(app);
        setting(app, Page::Devices);
        app.devices.open = Some("phone".into());
    }),
    ("set-devices-none", |app| setting(app, Page::Devices)),
    ("set-devices-new", |app| {
        devices(app);
        setting(app, Page::Devices);
        app.devices.hosting = true;
        app.devices.stage = Meeting::Open;
    }),
    ("set-devices-code", |app| {
        devices(app);
        setting(app, Page::Devices);
        app.devices.hosting = true;
        app.devices.stage = Meeting::Compare { name: "Pixel".into(), code: "482 913".into(), sure: false };
    }),
    ("set-devices-find", |app| {
        setting(app, Page::Devices);
        let found = |name: &str, system: &str, last: u8| Found {
            name: name.into(),
            system: system.into(),
            at: ([192, 168, 1, last], crate::link::PORT).into(),
        };
        app.devices.stage = Meeting::Looking {
            found: vec![found("Studio Mac", "Mac", 20), found("Gaming PC", "Windows computer", 31)],
            over: false,
        };
    }),
    ("set-devices-lost", |app| {
        setting(app, Page::Devices);
        app.devices.stage = Meeting::Looking { found: Vec::new(), over: true };
    }),
    ("devices-pick", |app| {
        rivals(app);
        clouds(app);
        devices(app);
        app.tab = Tab::Chat;
        app.sheet = Some(Sheet::Switcher);
    }),
    ("cloud-pick", |app| {
        rivals(app);
        clouds(app);
        app.tab = Tab::Chat;
        app.sheet = Some(Sheet::Switcher);
    }),
    ("cloud-ask", |app| {
        conversation(app);
        clouds(app);
        if let Some(message) = app.chat.messages.last_mut() {
            message.streaming = true;
            message.body.clear();
            message.ask = Some(crate::tools::Approval {
                id: 1,
                title: "Send this to the cloud?",
                text: "3 memories that fit this question".into(),
                note: Some("Large Open 120B runs at OpenRouter, outside this device. Orryn asks about memories once in each chat.".into()),
                accept: "Send",
                always: Some(crate::tools::Always::Cloud(crate::cloud::Kind::Memories)),
                rest: false,
                choices: Vec::new(),
                steps: Vec::new(),
            });
        }
    }),
    ("chat-choices", |app| {
        asks(app, crate::tools::Approval::question(1, "Which photos should I put in the album?", &["Only the ones from Rome", "The whole trip", "The best twenty"].map(String::from)));
    }),
    ("chat-plan-first", |app| {
        asks(app, crate::tools::Approval {
            id: 1,
            title: crate::agent::first::TITLE,
            text: "1. Make the folder Documents/Trips/Rome\n2. Move the 14 tickets and bookings from Downloads into it\n3. Write a list of them in Rome.md".into(),
            note: Some("Nothing has changed yet. To change the plan, say or type what should be different.".into()),
            accept: "Start",
            always: None,
            rest: false,
            choices: Vec::new(),
            steps: ["Make the folder Documents/Trips/Rome", "Move the 14 tickets and bookings from Downloads into it", "Write a list of them in Rome.md"].map(String::from).to_vec(),
        });
    }),
    ("chat-changed", |app| {
        conversation(app);
        let saved = |path: &str, written: Option<&str>, before: Option<&str>| crate::files::Saved {
            path: path.into(),
            written: written.unwrap_or_default().into(),
            before: before.map(String::from),
            from: None,
        };
        let moved = |path: &str, mark: &str, from: &str| crate::files::Saved { from: Some(from.into()), ..saved(path, Some(mark), None) };
        let message = &mut app.chat.messages[1];
        message.body = "The tickets are in Documents/Trips/Rome, and Rome.md lists them.".into();
        message.blocks = vec![
            UiBlock::Changed {
                command: "mv Downloads/*.pdf Documents/Trips/Rome/".into(),
                files: vec![
                    moved("Documents/Trips/Rome/train.pdf", "a", "Downloads/train.pdf"),
                    moved("Documents/Trips/Rome/hotel.pdf", "b", "Downloads/hotel.pdf"),
                    saved("Downloads/train.pdf", None, Some("c")),
                    saved("Downloads/hotel.pdf", None, Some("d")),
                    saved("Documents/Trips/list.txt", Some("e"), Some("f")),
                ],
                left: 0,
            },
            UiBlock::Changed { command: "write Rome.md".into(), files: vec![saved("Documents/Trips/Rome/Rome.md", Some("g"), None)], left: 0 },
        ];
    }),
    ("chat-trial", |app| {
        conversation(app);
        tried(app);
        let lines = [(Mark::Gap, ""), (Mark::Same, ".menu {"), (Mark::Gone, "  color: #444;"), (Mark::New, "  color: #1f3a4d;"), (Mark::New, "  background: #eef3f6;"), (Mark::Same, "}")];
        let lines = lines.map(|(mark, text)| Line { mark, text: text.into() }).to_vec();
        app.glimpses.put("lines:Website/css/site.css", Seen::Lines(lines));
        app.picks.insert(format!("msg-{}-2-b0-css/site.css-lines", app.chat.session_id), 1);
    }),
    ("chat-found", |app| {
        conversation(app);
        let path = "~/Documents/Home/Lease 2026.pdf";
        if let Some(message) = app.chat.messages.last_mut() {
            message.body = format!("```ui\ncard\n  file \"{path}\" \"Ends 30 June 2027, 2 months notice\"\n  facts \"More about it\"\n    \"Rent\": 1,240 a month\n    \"Landlord\": Northwind Homes\n    \"Pages\": 6\n```");
        }
        app.glimpses.put(&format!("page:{path}"), Seen::Page(paper()));
    }),
    ("bench", |app| {
        conversation(app);
        tried(app);
        app.sheet = Some(Sheet::Bench);
    }),
    ("notebook", |app| {
        use crate::files::Piece;
        conversation(app);
        let bars = [30, 55, 42, 88, 71, 96, 64].iter().enumerate();
        let chart = image::RgbImage::from_fn(560, 240, |x, y| {
            let inside = bars.clone().any(|(at, tall)| (x / 80) as usize == at && x % 80 > 14 && y > 236 - tall * 2);
            image::Rgb(if inside { [214, 150, 58] } else { [250, 249, 246] })
        });
        let mut png = Vec::new();
        let _ = chart.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png);
        app.book.name = "Rain in June".into();
        app.book.pieces = Some(Ok(vec![
            Piece::Text("## Rain in June\nHow much fell each day, in millimetres.".into()),
            Piece::Code { language: "python".into(), source: "days = [3, 5, 4, 9, 7, 10, 6]\nprint(sum(days), max(days))".into() },
            Piece::Output("44 10".into()),
            Piece::Code { language: "python".into(), source: "plot(days)".into() },
            Piece::Picture(png.into()),
        ]));
        app.sheet = Some(Sheet::Book);
    }),
    ("bench-empty", |app| {
        conversation(app);
        app.sheet = Some(Sheet::Bench);
    }),
    ("set-rules", |app| {
        use crate::house::{About, HouseRule};
        {
            let mut state = app.state.write();
            for (about, name, allow) in [
                (About::Folder, "Documents/Work", true),
                (About::Site, "example.com", false),
                (About::App, "Calendar", true),
            ] {
                state.settings.house.set(HouseRule { about, name: name.into(), allow });
            }
            state.settings.plan_first = true;
        }
        setting(app, Page::Assistant);
        app.rule = Some(super::settings::RuleForm::typed(About::Site, true, "news.example.org"));
    }),
    ("set-mcp", |app| setting(app, Page::Mcp)),
    ("set-mcp-open", |app| {
        services(app);
        setting(app, Page::Mcp);
        app.services.open = Some("notion".into());
        app.services.listed = Some(false);
    }),
    ("set-mcp-sign-in", |app| {
        services(app);
        setting(app, Page::Mcp);
        app.services.open = Some("linear".into());
    }),
    ("set-mcp-client", |app| {
        services(app);
        crate::mcp::set("linear", crate::mcp::Phase::Client("https://linear.example".into()));
        setting(app, Page::Mcp);
        app.services.open = Some("linear".into());
    }),
    ("set-mcp-program", |app| {
        setting(app, Page::Mcp);
        if let crate::mcp::add::Given::Servers(all) = crate::mcp::add::read("npx -y @modelcontextprotocol/server-filesystem ~/Documents") {
            app.services.waiting = all;
        }
    }),
    ("set-mcp-found", |app| {
        let found = |name: &str, maker: &str, about: &str| crate::mcp::add::Found {
            name: name.into(),
            maker: maker.into(),
            about: about.into(),
            url: format!("https://{maker}/mcp"),
        };
        setting(app, Page::Mcp);
        app.services = super::settings::Services::sample(
            "notion",
            vec![
                found("Notion", "notion.com", "Search, read and write pages and databases in your Notion workspace"),
                found("Notion Scheduler", "notionscheduler.app", "Plan posts from a Notion database"),
            ],
        );
    }),
    ("set-mcp-own", |app| {
        setting(app, Page::Mcp);
        app.services.own = Some(super::settings::Own::sample(super::settings::Sort::Link));
    }),
    ("set-mcp-own-program", |app| {
        services(app);
        setting(app, Page::Mcp);
        app.services.own = Some(super::settings::Own::sample(super::settings::Sort::Program));
    }),
    ("set-skills", |app| {
        skills(app);
        setting(app, Page::Skills);
        app.shelf.open = Some("weekly-report".into());
    }),
    ("set-skill-limits", |app| {
        skills(app);
        app.state.write().limit_skill("weekly-report", crate::skills::limits::Power::Web, false);
        setting(app, Page::Skills);
        app.shelf.open = Some("weekly-report".into());
        app.shelf.limiting = true;
    }),
    ("set-skills-served", |app| {
        skills(app);
        services(app);
        let digest = format!("sha256:{}", "0".repeat(64));
        let served = crate::skills::served::Served::of(&serde_json::json!({
            "uri": "skill://meeting-notes/SKILL.md",
            "frontmatter": { "name": "meeting-notes", "description": "Files meeting notes in the right Notion database" },
            "resources": [
                { "uri": "skill://meeting-notes/SKILL.md", "digest": digest, "size": 900 },
                { "uri": "skill://meeting-notes/fields.md", "digest": digest, "size": 400 },
            ],
        }));
        app.state.write().change_server("notion", |server| server.skills = served.into_iter().collect());
        setting(app, Page::Skills);
        app.shelf.open = Some("notion-meeting-notes".into());
    }),
    ("set-skill-write", |app| {
        setting(app, Page::Skills);
        app.shelf.writing = Some(Default::default());
    }),
    ("set-skill-add", |app| {
        setting(app, Page::Skills);
        let skills = vec![crate::skills::Draft {
            name: "meeting-notes".into(),
            about: "Turns rough meeting notes into decisions, owners and dates. Use when the user pastes notes from a meeting.".into(),
            source: "github.com/example/skills".into(),
            own: false,
            warnings: vec!["It has 1 script. Add it only if you trust who made it".into()],
            files: vec![("SKILL.md".into(), Vec::new()), ("scripts/tidy.py".into(), Vec::new())],
        }];
        app.shelf = super::settings::Shelf::sample(crate::bundle::Bundle { skills, ..Default::default() });
    }),
    ("set-bundle", |app| {
        use crate::skills::limits::{Limits, Power};
        setting(app, Page::Skills);
        let skill = |name: &str, about: &str| crate::skills::Draft {
            name: name.into(),
            about: about.into(),
            source: "github.com/example/team-starter".into(),
            own: false,
            warnings: Vec::new(),
            files: vec![("SKILL.md".into(), Vec::new())],
        };
        let way = crate::mcp::Way::Link { url: "https://mcp.linear.app/mcp".into(), headers: Default::default() };
        let start = crate::routines::Start::Time;
        let mut morning = crate::routines::Routine::new("Monday plan", "Look at my open tasks in Linear and write a short plan for the week.", start);
        (morning.at, morning.days, morning.on) = (Some(8 * 60 + 30), 1, false);
        app.shelf = super::settings::Shelf::sample(crate::bundle::Bundle {
            name: "team-starter".into(),
            about: "What a new colleague needs on the first day".into(),
            maker: "Example Team".into(),
            source: "github.com/example/team-starter".into(),
            skills: vec![skill("meeting-notes", "Turns rough meeting notes into decisions, owners and dates")],
            services: vec![crate::mcp::Server::new("Linear", way)],
            routines: vec![morning],
            limits: [("meeting-notes".to_string(), Limits::from([Power::Web]))].into(),
            notes: Vec::new(),
        });
    }),
    ("set-bundle-make", |app| {
        services(app);
        skills(app);
        routines(app);
        setting(app, Page::Skills);
        app.shelf.making = Some(super::settings::Making::sample("team-starter", "weekly-report", "notion"));
    }),
    ("set-activity", |app| {
        done(app);
        learned(app);
        setting(app, Page::Activity);
        app.unfolded = Some("Learned tasks");
    }),
    ("set-activity-none", |app| setting(app, Page::Activity)),
    ("chat", conversation),
    ("light", |app| {
        conversation(app);
        bright(app);
    }),
    ("models", |app| {
        sample_model(app);
        sample_facts(app);
        app.tab = Tab::Models;
    }),
    ("models-new", |app| {
        sample_facts(app);
        app.tab = Tab::Models;
    }),
    ("models-light", |app| {
        sample_model(app);
        sample_facts(app);
        app.tab = Tab::Models;
        bright(app);
    }),
    ("models-saved", |app| {
        sample_model(app);
        app.library.saved_only = true;
        app.tab = Tab::Models;
    }),
    ("compare", |app| {
        rivals(app);
        app.compare.open = true;
    }),
    ("compare-answers", |app| {
        rivals(app);
        app.compare.open = true;
        let sides = samples(app);
        app.compare.show("Why is the sky blue?", sides);
    }),
    ("compare-pick", |app| {
        rivals(app);
        app.compare.open = true;
        app.sheet = Some(Sheet::Rival(1));
    }),
    ("models-nothing", |app| {
        app.tab = Tab::Models;
        app.search = rune::TextEdit::new("zzgemma");
        app.search.focused = true;
        app.library.type_search("zzgemma");
        app.library.search = "zzgemma".into();
    }),
    ("model-detail", |app| {
        sample_model(app);
        sample_facts(app);
        app.tab = Tab::Models;
        let first = app.state.read().catalog.first().cloned();
        app.sheet = first.map(|m| Sheet::Model(Box::new(m)));
    }),
    ("photo-ready", |app| {
        photos(app, true);
        app.chat.photos = vec![sunset("Hills")];
        app.composer = rune::TextEdit::new("Which way was I facing?");
    }),
    ("photo-file", |app| {
        photos(app, true);
        app.sight = Default::default();
        app.chat.photos = vec![sunset("Hills"), sunset("Again")];
    }),
    ("photo-blind", |app| {
        photos(app, false);
        app.chat.photos = vec![sunset("Hills")];
    }),
    ("photo-chat", |app| {
        photos(app, true);
        app.chat.messages = vec![
            Message {
                id: 1,
                user: true,
                body: "What is in this photo?".into(),
                blocks: crate::photo::block(vec![sunset("Hills")]).into_iter().collect(),
                time: "09:41".into(),
                ..Message::default()
            },
            Message {
                id: 2,
                body: "A low sun over two lines of hills. The sky fades from deep blue to orange, so it is close to sunrise or sunset.".into(),
                time: "09:41".into(),
                ..Message::default()
            },
        ];
    }),
    ("photo-model", |app| {
        photos(app, true);
        app.tab = Tab::Models;
        let first = app.state.read().catalog.first().cloned();
        app.sheet = first.map(|m| Sheet::Model(Box::new(m)));
    }),
    ("filters", |app| {
        app.tab = Tab::Models;
        app.sheet = Some(Sheet::Filters);
    }),
    ("memory", |app| {
        let mut state = app.state.write();
        let _ = state.add_memory("Prefer direct tone with clear next actions");
        let _ = state.add_memory("Primary focus: Android and Rust engineering");
        drop(state);
        app.tab = Tab::Memory;
    }),
    ("settings", |app| app.tab = Tab::Settings),
    ("set-assistant", |app| setting(app, Page::Assistant)),
    ("set-helpers", |app| {
        rivals(app);
        setting(app, Page::Assistant);
        app.unfolded = Some("Helper model");
    }),
    ("chat-my-photo", |app| {
        personal(app);
        conversation(app);
        let photo = app.state.read().personal.photo(crate::personal::about::ME);
        if let (Some(message), Some((name, bytes))) = (app.chat.messages.last_mut(), photo) {
            message.body = "Here is your photo.".into();
            message.blocks = vec![UiBlock::Gallery { title: "Photo".into(), items: vec![crate::photo::attached(name, bytes)] }];
        }
    }),
    ("chat-page", |app| {
        browsing(app);
        page(Some(false), false);
    }),
    ("chat-page-open", |app| {
        browsing(app);
        page(Some(true), false);
    }),
    ("chat-page-yours", |app| {
        browsing(app);
        page(Some(true), true);
    }),
    ("chat-page-done", |app| {
        conversation(app);
        page(Some(true), false);
        crate::browse::change(|view| {
            view.busy = false;
            view.doing.clear();
            view.tabs.clear();
        });
    }),
    ("chat-steer", |app| {
        steered(app);
        let message = &mut app.chat.messages[1];
        message.streaming = true;
        message.body.clear();
        message.steps.push(AgentStep::running(StepKind::Tool, "Attaching invoice.pdf in Mail", None));
        message.steps.push(AgentStep::running(StepKind::Said, "And ask him to answer by Friday", None));
        app.chat.busy_sample();
        app.composer = rune::TextEdit::new("Copy me in too");
    }),
    ("chat-steered", steered),
    ("chat-trouble", |app| {
        conversation(app);
        if let Some(message) = app.chat.messages.last_mut() {
            message.steps.clear();
            message.blocks.clear();
            message.model_tag = Some("Nemotron".into());
            message.body = "No answer from the cloud model. OpenRouter does not offer this model any more. Choose another one in Settings, Cloud models.".into();
        }
    }),
    ("chat-helper", |app| {
        conversation(app);
        let step = |kind, label: &str, detail: &str| AgentStep::finished(kind, label, Some(detail.into()), true, Some(4_200));
        let inside = |step| AgentStep { inner: true, ..step };
        let message = &mut app.chat.messages[1];
        message.body = "The **deposit** is 1,350 euros and either side can end the lease with **75 days** of notice.".into();
        message.blocks.clear();
        message.steps = vec![
            step(StepKind::File, "Read the best matching parts", "lease.pdf"),
            AgentStep {
                output: Some("Deposit: 1,350 euros (clause 261). Notice: 75 days (clause 641).".into()),
                ..step(StepKind::Helper, "Asked a helper", "Read all of lease.pdf and return the deposit and the notice period")
            },
            inside(step(StepKind::Tool, "Read lease.pdf", "All 7 parts")),
            inside(step(StepKind::Web, "Read 4 of 5 sources", "usual notice period for a flat")),
            step(StepKind::Tool, "Read your calendar", "3 events today"),
        ];
        message.steps_open = false;
        message.opened.insert(1);
    }),
    ("set-voice", |app| setting(app, Page::Voice)),
    ("set-replies", |app| setting(app, Page::Replies)),
    ("set-web", |app| setting(app, Page::Web)),
    ("set-general", |app| setting(app, Page::General)),
    ("set-permissions", |app| setting(app, Page::Permissions)),
    ("set-storage", |app| {
        app.disk = super::Disk { models: 5_900_000_000, partial: 420_000_000, update: 96_000_000 };
        app.bench.measured(38_400_000);
        app.unfolded = Some("Speed limit");
        setting(app, Page::Storage);
    }),
    ("set-alerts", |app| setting(app, Page::Alerts)),
    ("set-backup", |app| setting(app, Page::Backup)),
    ("set-backup-file", |app| {
        setting(app, Page::Backup);
        app.safe.password = rune::TextEdit::new("a long password");
        app.safe.again = rune::TextEdit::new("a long password");
        app.safe.file = Some(rune::FileHandle::from_bytes("Orryn 2026-12-24.orryn", Vec::new()));
        app.safe.unlock = rune::TextEdit::new("a long password");
    }),
    ("set-updates", |app| setting(app, Page::Updates)),
    ("set-help", |app| setting(app, Page::Help)),
    ("set-support", |app| setting(app, Page::Support)),
    ("set-about", |app| setting(app, Page::About)),
    ("set-about-light", |app| {
        setting(app, Page::About);
        bright(app);
    }),
    ("set-support-light", |app| {
        setting(app, Page::Support);
        bright(app);
    }),
    ("set-general-light", |app| {
        setting(app, Page::General);
        bright(app);
    }),
    ("set-search", |app| {
        app.tab = Tab::Settings;
        app.setting_search = rune::TextEdit::new("down");
    }),
    ("palette", |app| {
        conversation(app);
        app.sheet = Some(Sheet::Palette);
    }),
    ("palette-meaning", |app| {
        conversation(app);
        shelf(app);
        app.palette = rune::TextEdit::new("holiday abroad");
        app.sheet = Some(Sheet::Palette);
        let found = app.state.read().sessions.iter().take(2).map(near).collect();
        app.recall.show("holiday abroad", found);
    }),
    ("palette-offer", |app| {
        conversation(app);
        app.palette = rune::TextEdit::new("holiday abroad");
        app.sheet = Some(Sheet::Palette);
    }),
    ("palette-find", |app| {
        conversation(app);
        app.palette = rune::TextEdit::new("voice");
        app.sheet = Some(Sheet::Palette);
    }),
    ("menu", |app| {
        conversation(app);
        app.menu = Some((1, 120.0, 160.0));
    }),
    ("voice", |app| talk(app, crate::voice::Stage::Listening)),
    ("voice-rest", |app| {
        float(app, crate::voice::Stage::Speaking);
        app.voice.hush();
        app.voice.floating = false;
        app.voice.open = true;
        app.voice.shown = Some(crate::voice::Stage::Idle);
    }),
    ("voice-think", |app| talk(app, crate::voice::Stage::Thinking)),
    ("voice-speak", |app| talk(app, crate::voice::Stage::Speaking)),
    ("voice-light", |app| {
        talk(app, crate::voice::Stage::Speaking);
        bright(app);
    }),
    ("voice-setup", |app| app.voice.open = true),
    ("work", |_| std::mem::forget(at_work())),
    ("work-ask", |_| {
        let work = at_work();
        let ask = crate::tools::Approval {
            id: 1,
            title: "Press “Send” in Mail?",
            text: "To Omar, with the invoice for March attached".into(),
            note: None,
            accept: "Send",
            always: None,
            rest: false,
            choices: Vec::new(),
            steps: Vec::new(),
        };
        show::ask(&work.0, &ask, |_| {});
        std::mem::forget(work);
    }),
    ("work-note", |_| {
        let work = at_work();
        show::point("Press this to send your answer to everyone in the thread");
        std::mem::forget(work);
    }),
    ("work-heard", |_| {
        let work = at_work();
        show::can_hear(true);
        show::hear(Some("send it to Omar, not to"));
        std::mem::forget(work);
    }),
    ("work-talk", |_| {
        let work = at_work();
        show::can_hear(true);
        show::talk(true);
        show::hear(Some("send it to Omar, not to"));
        std::mem::forget(work);
    }),
    ("work-write", |_| {
        let work = at_work();
        show::talk(true);
        std::mem::forget(work);
    }),
    ("work-yours", |_| {
        let work = at_work();
        show::yours(true);
        std::mem::forget(work);
    }),
    ("work-lost", |_| {
        let work = at_work();
        show::lost("There is no button called “Send” in Mail now. Looking for another way");
        std::mem::forget(work);
    }),
    ("work-done", |_| {
        let work = at_work();
        show::finish(&work.0, show::End::told("The invoice was sent to Omar. It went out at 10:24 with the file attached.", true));
        std::thread::sleep(std::time::Duration::from_millis(700));
    }),
    ("work-undo", |_| {
        let work = at_work();
        let saved = crate::files::Saved { path: "Documents/Report.docx".into(), written: String::new(), before: None, from: None };
        let end = show::End::told("The numbers are in your report. It is in Documents.", true);
        show::finish(&work.0, end.with(vec![saved]));
        std::thread::sleep(std::time::Duration::from_millis(700));
    }),
    ("work-small", |_| show::small("3 of 5")),
    ("panel", |app| float(app, crate::voice::Stage::Listening)),
    ("panel-think", |app| float(app, crate::voice::Stage::Thinking)),
    ("panel-answer", |app| float(app, crate::voice::Stage::Speaking)),
    ("panel-idle", |app| {
        float(app, crate::voice::Stage::Listening);
        app.voice.said.clear();
        app.voice.part.clear();
        app.voice.reply = None;
    }),
    ("panel-watch", |app| {
        float(app, crate::voice::Stage::Speaking);
        app.voice.screen = Some("Safari".into());
    }),
    ("panel-ask", |app| {
        float(app, crate::voice::Stage::Waiting);
        if let Some(message) = app.chat.messages.last_mut() {
            message.streaming = true;
            message.body.clear();
            message.ask = Some(crate::tools::Approval {
                id: 1,
                title: "Press Send in Messages?",
                text: "To Sara: I will be ten minutes late".into(),
                note: None,
                accept: "Send",
                always: None,
                rest: false,
                choices: Vec::new(),
                steps: Vec::new(),
            });
        }
    }),
    ("panel-timer", |app| {
        float(app, crate::voice::Stage::Listening);
        app.voice.said = "Set a timer for ten minutes".into();
        app.voice.noted = "Timer set for ten minutes.".into();
        let length = std::time::Duration::from_secs(600);
        app.timers.start("voice-1", "ten minutes", length, crate::timers::now());
    }),
    ("panel-type", |app| {
        float(app, crate::voice::Stage::Listening);
        app.voice.typing = true;
        app.voice.said.clear();
    }),
    ("rich", rich),
    ("ui-compare", |app| showcase(app, 0)),
    ("ui-budget", |app| showcase(app, 1)),
    ("ui-quiz", |app| showcase(app, 2)),
    ("ui-trip", |app| showcase(app, 3)),
    ("ui-charts", |app| showcase(app, 4)),
    ("ui-tabs", |app| showcase(app, 5)),
    ("ui-plan", |app| showcase(app, 6)),
    ("ui-dashboard", |app| showcase(app, 7)),
    ("ui-form", |app| showcase(app, 8)),
    ("ui-messy", |app| showcase(app, 9)),
    ("ui-trend", |app| showcase(app, 10)),
    ("ui-long", |app| showcase(app, 11)),
    ("ui-timer", |app| showcase(app, 12)),
    ("ui-files", |app| showcase(app, 13)),
    ("ui-quiz-done", |app| {
        showcase(app, 2);
        for (question, picked) in [("q1", "Paris"), ("q2", "Sydney")] {
            let key = format!("msg-{}-2-ui1/{question}", app.chat.session_id);
            app.values.insert(key, picked.into());
        }
    }),
    ("ui-streaming", |app| {
        showcase(app, 10);
        if let Some(last) = app.chat.messages.last_mut() {
            last.body.truncate(last.body.find("  stat \"Steps").unwrap_or(40));
            last.streaming = true;
        }
    }),
    ("ui-light", |app| {
        showcase(app, 0);
        bright(app);
    }),
];

pub const SHOWCASE: &[(&str, &str)] = &[
    (
        "Compare the Pixel 9 and iPhone 16",
        "Here is how they compare.\n```ui\ncard \"Pixel 9 vs iPhone 16\"\n  row\n    stat \"Pixel 9\" \"$799\"\n    stat \"iPhone 16\" \"$799\"\n  table \"Specs\"\n    Spec | Pixel 9 | iPhone 16\n    Battery | 4700 mAh* | 3561 mAh\n    Screen | 6.3 in* | 6.1 in\n    Storage | 128 GB | 128 GB\n  callout \"Pick\" \"Choose the Pixel for battery life, the iPhone for video.\" tone=good\n```\nWant a closer look at the cameras?",
    ),
    (
        "Help me see if my rent is okay",
        "Move the sliders to try your numbers.\n```ui\ncard \"Rent check\"\n  slider income \"Monthly income\" 1000 10000 4000 unit=\"$\"\n  slider rent \"Rent\" 300 5000 1200 unit=\"$\"\n  stat \"Left each month\" \"${income - rent}\"\n  progress \"Share of income\" {rent / income * 100}\n  callout \"Guide\" \"Many people aim to keep rent under 30% of income.\" tone=warn\n  button \"Ask about this\" > Is {rent} rent okay for {income} income?\n```",
    ),
    (
        "Quiz me on capitals",
        "Two to start.\n```ui\ncard \"Capital quiz\"\n  choose q1 \"What is the capital of France?\" \"Rome\" \"Paris\" \"Madrid\" right=\"Paris\" why=\"It has been the capital since 987.\"\n  choose q2 \"And of Australia?\" \"Sydney\" \"Canberra\" \"Perth\" right=\"Canberra\" why=\"It was built as a compromise between Sydney and Melbourne.\"\n  stat \"Score\" \"{score} of {questions}\"\n  button \"Next question\" > Ask me another capital\n```",
    ),
    (
        "Plan a weekend in Paris",
        "A relaxed weekend.\n```ui\ncard \"Weekend in Paris\"\n  facts \"Trip\"\n    Where: Paris\n    When: Friday to Sunday\n    Budget: 600\n  step \"Friday\" \"Arrive, walk along the Seine\"\n  step \"Saturday\" \"Louvre in the morning, Montmartre at night\"\n  step \"Sunday\" \"Market, then the train home\"\n  check \"Passport\"\n  check \"Train tickets\"\n  check \"Museum pass\"\n  link \"Visit Paris\" https://www.parisinfo.com\n```",
    ),
    (
        "Show my spending this year",
        "Here is the year so far.\n```ui\ncard \"Spending\"\n  chart \"By month\"\n    Jan: 1200\n    Feb: 950\n    Mar: 1400\n    Apr: 1100\n  line \"Income and spending\" \"Income\" \"Spending\"\n    Jan: 2000 | 1200\n    Feb: 2000 | 950\n    Mar: 2100 | 1400\n    Apr: 2100 | 1100\n  share \"Where it goes\"\n    Rent: 55\n    Food: 25\n    Fun: 20\n```",
    ),
    (
        "Explain Rust ownership in sections",
        "Three parts.\n```ui\ntabs\n  tab \"Owner\"\n    text \"Each value has one owner.\"\n    bullet \"When the owner goes out of scope, the value is dropped\"\n  tab \"Borrow\"\n    text \"You can lend a value out without giving it away.\"\n    badge \"& and &mut\"\n  tab \"Lifetimes\"\n    text \"The compiler checks that borrows never outlive their owner.\"\n```",
    ),
    (
        "Plan my training week",
        "Here is a simple week.\n```ui\ncard \"Training week\"\n  plan 2\n    Mobility and a short run\n    Strength\n    Rest day\n    Long run\n  each d \"Mon | Run; Tue | Strength; Wed | Rest; Thu | Swim\"\n    row\n      badge \"{d_1}\"\n      text \"{d_2}\"\n```",
    ),
    (
        "Give me a project health summary",
        "Looking healthy.\n```ui\ncard \"Project health\"\n  row\n    stat \"Open issues\" \"14\"\n    stat \"Closed this week\" \"9\"\n  row\n    ring \"Tests passing\" 92\n    ring \"Coverage\" 78\n  rating \"Team mood\" 4.5\n  row\n    badge \"On track\"\n    badge \"2 blockers\"\n  divider\n  note \"Updated today\"\n```",
    ),
    (
        "Make me a simple order form",
        "Fill this in.\n```ui\ncard \"Coffee order\"\n  input name \"Your name\"\n  choose size \"Size\" \"Small\" \"Medium\" \"Large\"\n  toggle oat \"Oat milk\"\n  slider shots \"Extra shots\" 0 4 1\n  stat \"Summary\" \"{size}, {shots} extra shots\"\n  button \"Order\" > Order a {size} coffee for {name}\n```",
    ),
    (
        "Quick facts about Zig",
        "Some quick facts.\n```ui\n- card 'Zig'\n  - stat 'Born' '2016'\n  - progress 'Popularity' {40 + 5}\n  - text 'A small systems language'\n  - mysterious 'thing' 'here'\n  - link 'Docs' https://example.com/zig\n  - stat 'Missing value'\n```",
    ),
    (
        "How am I doing this week?",
        "Steady progress.\n```ui\ncard \"This week\"\n  row\n    stat \"Steps\" \"8,420\" \"+12%\" trend=\"4,5,6,5,7,8\"\n    stat \"Sleep\" \"7h 10m\" \"-5%\" trend=\"8,7,7,6,7,7\"\n  stat \"Steps today\" \"8,420\"\n```",
    ),
    (
        "Explain my options",
        "Here is a long one.\n```ui\ncard \"A title that is quite long and has to wrap onto a second line on a narrow phone\"\n  callout \"Heads up\" \"This is a very long explanation that should wrap neatly across several lines without clipping or overflowing the card edge on a small screen.\" tone=warn\n  row\n    badge \"New\"\n    text \"A long line of text beside a badge that must wrap beside it, not under it.\"\n  button \"A button with a rather long label that wraps\" > Tell me more\n```",
    ),
    (
        "Help me focus for an hour",
        "Two rounds, then a longer break.\n```ui\ncard \"Focus hour\"\n  timer \"Work\" 25m\n  timer \"Break\" 5m\n  countdown \"New year\" 2030-01-01\n  deck\n    card \"Before you start\"\n      text \"Put the phone in another room.\"\n    card \"While you work\"\n      text \"Write stray thoughts on paper and carry on.\"\n    card \"On the break\"\n      text \"Stand up and look out of a window.\"\n```",
    ),
    (
        "Find my resident ID on my phone and show where it is",
        "```ui\ncard \"Resident ID found\"\n  row\n    stat \"Name\" \"Sara Khan Abdul Rahman\"\n    stat \"Expires\" \"22 May 2026\"\n  file \"/storage/emulated/0/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Documents/Sent/Resident ID_22-05-2026.pdf\" \"Resident ID, 1 page\" on=\"Pixel 9 Pro\"\n  facts \"Also found\"\n    \"Scan\": /storage/emulated/0/Documents/Adobe Scan/SCAN_20250116_112112288.pdf\n    \"Folder\": /storage/emulated/0/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Documents/Sent/\n    \"Sponsor\": Northwind Network Solutions for Industry\n    \"Reference\": NORTHWIND_NETWORK_SOLUTIONS_FOR_INDUSTRY_2026_0000418\n    \"Device\": Pixel 9 Pro\n  callout \"Preview\" \"The file was opened on your phone screen.\" tone=good\n```\n\n### Summary\n\n- **File path:** `/storage/emulated/0/Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Documents/Sent/Resident ID_22-05-2026.pdf`\n- **Also searched:** `Documents`, `Downloads`",
    ),
];

fn home(app: &mut App) {
    sample_model(app);
    app.state.write().settings.set_up = true;
}

fn shelf(app: &mut App) {
    let now = chrono::Local::now().timestamp();
    let one = |id: &str, title: &str, days: i64, pinned: bool, folder: Option<&str>| crate::state::ChatSession {
        id: id.into(),
        title: title.into(),
        model_name: Some("SmolLM2".into()),
        updated_at: now - days * 86_400,
        pinned,
        folder: folder.map(Into::into),
        ..Default::default()
    };
    app.state.write().sessions = vec![
        one("1", "Plan my week around three priorities", 0, true, None),
        one("2", "Write the release notes for the spring update", 0, false, Some("Work")),
        one("3", "Compare two insurance offers", 1, false, None),
        one("4", "Questions for the design review", 3, false, Some("Work")),
        one("5", "Spanish phrases for the trip", 4, false, Some("Travel")),
        one("6", "Why is the sky blue?", 20, false, None),
    ];
    app.state.write().sessions[2].parted = Some(crate::state::Parted { chat: "6".into(), ..Default::default() });
}

fn work(app: &mut App) {
    app.state.write().change_project("Work", |project| {
        project.instruct("Answer in short points. The spring update ships on 12 March and prices are in euros.");
        for (name, words) in [("Spring plan.docx", 1_840), ("Price list.xlsx", 420), ("Interview notes.md", 2_310)] {
            let _ = project.add(crate::projects::File::new(name, &"word ".repeat(words)));
        }
    });
}

fn ahead(app: &mut App) {
    use crate::ahead::{Act, Kind, Offer};
    home(app);
    shelf(app);
    let one = |kind, title: &str, why: &str, act| Offer {
        key: title.into(),
        kind,
        title: title.into(),
        why: why.into(),
        act,
        until: i64::MAX,
    };
    app.state.write().ahead.offers = vec![
        one(Kind::Event, "Get ready for Design review", "In your calendar today at 15:00", Act::Ask("Help me get ready".into())),
        one(
            Kind::GoOn,
            "Go on with “Compare two insurance offers”",
            "2 of 5 steps are done",
            Act::Open { chat: "3".into(), say: None },
        ),
        one(
            Kind::Habit,
            "How is the weather for my run?",
            "You asked this on 4 days. Orryn can do it for you at 06:45",
            Act::Routine(crate::routines::Routine::default()),
        ),
    ];
}

fn lesson(app: &mut App) {
    conversation(app);
    let step = |tool: &str, label: &str| AgentStep {
        call: Some(crate::agent::Called { tool: tool.into(), arguments: serde_json::json!({}) }),
        ..AgentStep::finished(StepKind::Tool, label, None, true, Some(420))
    };
    if let Some(reply) = app.chat.messages.last_mut() {
        reply.steps = vec![
            step("list_calendar", "Read your calendar"),
            step("find_files", "Looked for last week's report"),
            step("write_file", "Wrote week.md"),
        ];
    }
}

fn service_page(app: &mut App) {
    conversation(app);
    let input = serde_json::json!({ "month": "October" });
    let shown = crate::mcp::view::Shown {
        server: "sample".into(),
        service: "Budget".into(),
        tool: "month".into(),
        title: "Plan a month".into(),
        uri: "ui://budget/month".into(),
        input,
        ..Default::default()
    };
    let session = app.chat.session_id.clone();
    if let Some(reply) = app.chat.messages.last_mut() {
        reply.blocks = vec![UiBlock::App(Box::new(shown))];
        let sent = serde_json::json!({ "month": "October", "groceries": 420 });
        let desk = super::apps::Desk::sample("save_month", "Save month", sent);
        app.pages.desks.insert(super::apps::key(&session, reply.id, 0), desk);
    }
}

fn bright(app: &mut App) {
    let mut state = app.state.write();
    state.settings.follow_system = false;
    state.settings.dark_mode = false;
}

fn versions(app: &mut App) {
    conversation(app);
    app.chat.edited_sample();
}

fn parted(app: &mut App) {
    conversation(app);
    app.chat.persist(&app.state);
    let reply = app.chat.messages.iter().find(|message| !message.user).map_or(0, |message| message.id);
    app.chat.branch(reply, &app.state);
}

fn routines(app: &mut App) {
    use crate::routines::{Start, Watch};

    let one = |name: &str, ask: &str, at, days, on| crate::routines::Routine {
        id: name.into(),
        name: name.into(),
        ask: ask.into(),
        at,
        days,
        on,
        ..Default::default()
    };
    let start = |name: &str, ask: &str, start| crate::routines::Routine { id: name.into(), ..crate::routines::Routine::new(name, ask, start) };
    app.state.write().settings.routines = vec![
        one("Good morning", "What is on my calendar today, and how much battery do I have?", Some(450), 0b001_1111, true),
        one("Leaving home", "What is my next event, and where is it?", None, 0, true),
        start("Drink some water", "", Start::Every(120)),
        start("New jobs", "Tell me which of these suit me", Start::Change(Watch::Page("https://example.com/jobs".into()))),
        start("Check my changes", "Run the tests of the project I changed and fix what fails", Start::Work(String::new())),
    ];
}

fn clouds(app: &mut App) {
    let model = |id: &str, name: &str, context, sees, tools, free| Model {
        id: id.into(),
        name: name.into(),
        context,
        sees,
        tools,
        free,
        thinks: matches!(id, "deep" | "main" | "opus" | "chat"),
        cost: match id {
            "coder" | "opus" => Some(Cost { read: 4.0, write: 20.0 }),
            "swift" | "deep" => Some(Cost { read: 0.25, write: 1.2 }),
            "maths" | "tongues" | "tiny" => Some(Cost { read: 0.05, write: 0.2 }),
            _ => None,
        },
        ..Model::default()
    };
    let one = |id: &str, service, models: Vec<Model>, picked: &[&str]| Account {
        id: id.into(),
        models,
        picked: picked.iter().map(|id| (*id).into()).collect(),
        ..Account::new(service, "", "sample")
    };
    let router = one(
        "router",
        Service::OpenRouter,
        vec![
            model("large", "Large Open 120B", 131_072, false, true, true),
            model("vision", "Vision Open 27B", 262_144, true, true, true),
            model("story", "Story Writer 70B", 32_768, false, false, true),
            model("coder", "Coder Pro", 1_000_000, true, true, false),
            model("swift", "Swift Mini", 200_000, true, true, false),
            model("deep", "Deep Thinker", 200_000, false, true, false),
            model("maths", "Maths 32B", 65_536, false, false, false),
            model("tongues", "Many Languages 35B", 131_072, false, true, false),
            model("tiny", "Tiny 8B", 131_072, false, true, false),
        ],
        &["large", "coder"],
    );
    let plan = Account {
        plan: Some(Plan::default()),
        ..one("plan", Service::ChatGpt, vec![model("main", "Main Model", 400_000, true, true, false)], &["main"])
    };
    let claude = one(
        "claude",
        Service::Claude,
        vec![model("opus", "Claude Opus", 1_000_000, true, true, false), model("haiku", "Claude Haiku", 200_000, true, true, false)],
        &["opus"],
    );
    let seek = one("seek", Service::DeepSeek, vec![model("chat", "DeepSeek Chat", 131_072, false, true, false)], &["chat"]);
    crate::cloud::keep(
        "router",
        Limits { left: Some(38), of: Some(50), free_only: true, ..Limits::default() },
    );
    let mut state = app.state.write();
    let deep = router.models[3].clone();
    state.clouds = vec![router, plan, claude, seek];
    state.spend("router", &deep, 412_000, 38_000);
    state.spend("router", &deep, 96_000, 12_000);
    state.settings.active_model = Some(crate::cloud::model_id("router", "large"));
    state.sync_engine_label();
}

fn devices(app: &mut App) {
    let model = |id: &str, name: &str, context, sees, tools, thinks, via: &str| Model {
        id: id.into(),
        name: name.into(),
        context,
        sees,
        tools,
        thinks,
        via: via.into(),
        ..Model::default()
    };
    let one = |id: &str, name: &str, system: &str, base: &str, models: Vec<Model>| Account {
        id: id.into(),
        name: name.into(),
        system: system.into(),
        models,
        tasks: true,
        ..Account::new(Service::Computer, base, id)
    };
    let trusted = |id: &str, name: &str, system: &str| Device {
        id: id.into(),
        key: id.into(),
        name: name.into(),
        system: system.into(),
        since: 0,
        seen: 0,
        tasks: true,
        sync: true,
        clouds: true,
        own: Default::default(),
    };
    let desk = one(
        "desk",
        "Studio Mac",
        "Mac",
        "192.168.1.20:47632",
        vec![
            model("large", "Large Open 30B", 32_768, true, true, true, ""),
            model("coder", "Coder Open 14B", 65_536, false, true, false, ""),
            model("far", "Main Model", 400_000, true, true, true, "ChatGPT"),
        ],
    );
    let pixel = one(
        "phone",
        "Pixel",
        "Android phone",
        "192.168.1.31:47632",
        vec![model("small", "Small Open 4B", 8_192, true, true, false, ""), model("tiny", "Tiny 1B", 8_192, false, true, false, "")],
    );
    ["desk", "phone"].into_iter().for_each(crate::link::standby::note);
    let mut state = app.state.write();
    state.settings.share = true;
    state.settings.active_model = Some(crate::cloud::model_id("desk", "large"));
    state.clouds.extend([desk, pixel]);
    state.devices = vec![trusted("desk", "Studio Mac", "Mac"), trusted("phone", "Pixel", "Android phone")];
    state.sync_engine_label();
}

fn services(app: &mut App) {
    use crate::mcp::{Phase, Rule, Server, Tool, Way, set};
    let tool = |name: &str, about: &str, reads| Tool {
        name: name.into(),
        about: about.into(),
        reads,
        ..Tool::default()
    };
    let one = |id: &str, name: &str, link: &str, tools: Vec<Tool>| {
        let way = Way::Link { url: link.into(), headers: Default::default() };
        Server { id: id.into(), tools, ..Server::new(name, way) }
    };
    let mut notion = one("notion", "Notion", "https://mcp.notion.com/mcp", vec![
        tool("search", "Finds pages and databases by their words", true),
        tool("fetch", "Reads one page", true),
        tool("create_pages", "Makes one or more new pages in a place you choose", false),
        tool("update_page", "Changes the text or the properties of a page", false),
        tool("move_pages", "Moves pages to another place", false),
    ]);
    notion.set_rule("search", Rule::Allow);
    notion.set_rule("fetch", Rule::Allow);
    notion.set_rule("move_pages", Rule::Off);
    notion.shares = shared();
    let linear = one("linear", "Linear", "https://mcp.linear.app/mcp", Vec::new());
    set("notion", Phase::Ready);
    set("linear", Phase::SignIn);
    app.state.write().servers = vec![notion, linear];
}

fn shared() -> Vec<crate::mcp::shares::Share> {
    use crate::mcp::shares::{Field, Kind, Share};
    let one = |kind, key: &str, title: &str, about: &str| Share { kind, key: key.into(), title: title.into(), about: about.into(), ..Share::default() };
    let field = |name: &str, about: &str, needed| Field { name: name.into(), about: about.into(), needed };
    let mut review = one(Kind::Prompt, "weekly_review", "Weekly review", "Looks back at the week of one team and says what is next");
    review.fields = vec![field("team", "Whose week it is", true), field("tone", "Short, friendly or formal", false)];
    vec![
        review,
        one(Kind::Prompt, "tidy_notes", "Tidy my notes", "Turns rough notes into a clean page"),
        one(Kind::File, "notion://plans/launch", "Launch plan", "Who does what until the launch"),
        one(Kind::File, "notion://notes/budget", "Budget 2027.md", ""),
        one(Kind::File, "notion://notes/team", "Team handbook", "How the team works together"),
    ]
}

fn skills(app: &mut App) {
    use crate::skills::{Origin, Skill};
    let one = |name: &str, about: &str, origin, source: &str| Skill {
        name: name.into(),
        about: about.into(),
        origin,
        source: source.into(),
        ..Skill::default()
    };
    app.state.write().skills = vec![
        one("weekly-report", "When I ask for my weekly report", Origin::Own, ""),
        one("meeting-notes", "Turns rough meeting notes into decisions, owners and dates", Origin::Added, "github.com/example/skills"),
        one("pdf", "Reads and fills PDF files", Origin::Other, "~/.claude/skills"),
        one("slides", "Makes slides from an outline", Origin::Other, "~/.codex/skills"),
    ];
}

fn learned(app: &mut App) {
    use crate::screen::{learned::Task, steps};
    for (asked, lines) in [
        ("Play my workout list", ["open Music", "tap 'Library'", "tap 'Workout'"]),
        ("Turn on dark theme", ["open Settings", "tap 'Display'", "tap 'Dark theme'"]),
    ] {
        let steps = lines.iter().filter_map(|line| steps::read(line)).collect();
        app.state.write().tasks.push(Task { asked: asked.into(), steps, used: 2 });
    }
}

fn done(app: &mut App) {
    let step = |kind, label: &str, detail: &str| AgentStep::finished(kind, label, Some(detail.into()), true, Some(420));
    let message = crate::state::SavedMessage {
        id: 2,
        time: "09:41".into(),
        steps: vec![
            step(StepKind::Tool, "Read your calendar", "3 events today"),
            step(StepKind::Web, "Searched the web", "rust release notes"),
        ],
        blocks: vec![UiBlock::Saved {
            path: "~/Documents/week.md".into(),
            written: "plan".into(),
            before: None,
        }],
        ..Default::default()
    };
    app.state.write().sessions = vec![crate::state::ChatSession {
        id: "one".into(),
        title: "Plan my week".into(),
        updated_at: chrono::Local::now().timestamp(),
        messages: vec![message],
        ..Default::default()
    }];
}

fn personal(app: &mut App) {
    use crate::personal::{Copy, Document, Owner, Person, Profile, Sort};
    let photo = crate::photo::portrait(&sunset("me").bytes).unwrap_or_default();
    let link = |text: &str| crate::personal::links::read(text, None).unwrap_or_default();
    let profile = Profile {
        name: "Sara Khan".into(),
        written: "سارة خان".into(),
        city: "Rome".into(),
        work: "Nurse at a children's hospital".into(),
        answers: "Short, with metric units".into(),
        photo: photo.clone(),
        links: vec![link("https://www.linkedin.com/in/sarakhan"), link("https://www.instagram.com/sara.khan"), link("sarakhan.example")],
        changed_at: 1,
    };
    let person = |id: &str, name: &str, relation: &str| Person { id: id.into(), name: name.into(), relation: relation.into(), ..Person::default() };
    let today = chrono::Local::now().date_naive();
    let paper = |id: &str, sort: Sort, left: i64| Document {
        id: id.into(),
        sort,
        name: "SARA KHAN".into(),
        number: "X0000000".into(),
        expires: Some(today + chrono::Duration::days(left)),
        copies: vec![Copy::new("scan.jpg", sunset("scan").bytes)],
        ..Document::default()
    };
    let omar = Person { photo, ..person("omar", "Omar Khan", "Brother") };
    let mut state = app.state.write();
    state.personal.papers = vec![
        paper("id", Sort::ResidentId, 24),
        paper("pass", Sort::Passport, 1240),
        Document { owner: Some(Owner::from(&omar)), ..paper("licence", Sort::Licence, -12) },
    ];
    state.personal.people = vec![omar, person("lina", "Lina Haddad", "Daughter")];
    state.personal.profile = profile.clone();
    drop(state);
    app.personal = super::settings::Personalize::of(&profile);
}

fn reminder(app: &mut App, nudge: Nudge) {
    home(app);
    shelf(app);
    app.sheet = Some(Sheet::Nudge(nudge));
}

fn setting(app: &mut App, page: Page) {
    app.tab = Tab::Settings;
    app.setting = Some(page);
}

fn talk(app: &mut App, stage: crate::voice::Stage) {
    conversation(app);
    app.voice.open = true;
    app.voice.shown = Some(stage);
    app.voice.said = "What should I do this week?".into();
    if stage == crate::voice::Stage::Speaking {
        app.voice.pretend("You have two free mornings, so start with the desktop build.");
    }
    for (group, bands) in app.voice.levels.bands.iter().enumerate() {
        bands.set(std::array::from_fn(|i| {
            0.5 + 0.45 * ((group * 4 + i) as f32 * 1.3).sin()
        }));
    }
}

fn at_work() -> (crate::agent::Stop, show::Turn) {
    let stop = crate::agent::Stop::default();
    let turn = show::begin(&stop);
    show::say("Pressing “Send” in Mail…");
    let place = show::Place { display: 0, area: [900.0, 520.0, 96.0, 36.0], room: [1280.0, 800.0] };
    std::thread::sleep(show::aim(&place));
    (stop, turn)
}

fn float(app: &mut App, stage: crate::voice::Stage) {
    talk(app, stage);
    app.voice.open = false;
    app.voice.floating = true;
    let answer = stage == crate::voice::Stage::Speaking;
    if stage == crate::voice::Stage::Listening {
        app.voice.said.clear();
        return;
    }
    let steps = vec![AgentStep::running(StepKind::Tool, "Reading your calendar", None)];
    app.chat.messages = vec![Message {
        id: 2,
        body: if answer {
            "You have two free mornings, Tuesday and Thursday. Start with the desktop build on Tuesday.".into()
        } else {
            String::new()
        },
        streaming: !answer,
        steps: if answer { Vec::new() } else { steps },
        ..Message::default()
    }];
    app.voice.reply = Some(2);
}

pub(super) fn showcase(app: &mut App, at: usize) {
    sample_model(app);
    let Some((ask, reply)) = SHOWCASE.get(at) else {
        return;
    };
    app.chat.messages = vec![
        Message { id: 1, user: true, body: (*ask).into(), time: "09:41".into(), ..Message::default() },
        Message { id: 2, body: (*reply).into(), time: "09:41".into(), ..Message::default() },
    ];
}

fn rich(app: &mut App) {
    sample_model(app);
    app.chat.attachment = Some(("notes.md".into(), String::new()));
    app.chat.messages = vec![
        Message { id: 1, user: true, body: "Show me what you can render".into(), ..Message::default() },
        Message {
            id: 2,
            body: "Code:\n\n```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\nA diagram:\n\n```mermaid\ngraph LR\n  You --> Orryn --> Answer\n```\n\nMath: $e^{i\\pi} + 1 = 0$".into(),
            time: "09:41".into(),
            ..Message::default()
        },
    ];
}

fn sample_model(app: &mut App) {
    let mut state = app.state.write();
    let Some(first) = state.catalog.first().cloned() else {
        return;
    };
    state
        .model_status
        .insert(first.id.clone(), ModelStatus::Downloaded);
    state.settings.active_model = Some(first.id);
    state.sync_engine_label();
}

fn rivals(app: &mut App) {
    sample_model(app);
    sample_facts(app);
    let mut state = app.state.write();
    let ids: Vec<_> = state.catalog.iter().skip(1).take(2).map(|model| model.id.clone()).collect();
    for id in ids {
        state.model_status.insert(id, ModelStatus::Downloaded);
    }
    drop(state);
    app.tab = Tab::Models;
}

fn samples(app: &App) -> Vec<Side> {
    let answers = [
        ("Sunlight is made of every colour. As it passes through the air, tiny gas molecules scatter **blue light** much more than red, so blue reaches your eyes from every direction.\n\nAt sunset the light travels through more air, most of the blue is scattered away, and the sky looks red.", 41.0, 400),
        ("The sky is blue because of **Rayleigh scattering**:\n\n1. Light hits molecules of nitrogen and oxygen.\n2. Short waves, like blue, scatter the most.\n3. That scattered blue fills the sky.", 18.0, 1300),
    ];
    let state = app.state.read();
    let mine = state.catalog.iter().filter(|model| state.model_status.get(&model.id) == Some(&ModelStatus::Downloaded));
    mine.zip(answers)
        .map(|(model, (text, speed, wait))| Side {
            stage: Stage::Done,
            text: text.into(),
            speed,
            first_word: Some(std::time::Duration::from_millis(wait)),
            ..Side::new(model.clone())
        })
        .collect()
}

fn paper() -> Arc<[u8]> {
    const SIZE: [u32; 2] = [420, 594];
    let picture = image::RgbImage::from_fn(SIZE[0], SIZE[1], |x, y| {
        let line = y > 90 && y < 480 && y % 26 < 7 && x > 48 && x < 372 - (y / 26 * 37) % 120;
        let head = (48..68).contains(&y) && (48..230).contains(&x);
        image::Rgb(if head { [70, 70, 74] } else if line { [176, 176, 172] } else { [250, 249, 246] })
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    let _ = picture.write_to(&mut bytes, image::ImageFormat::Jpeg);
    bytes.into_inner().into()
}

fn sunset(name: &str) -> crate::genui::Picture {
    const SIZE: [u32; 2] = [960, 640];
    let picture = image::RgbImage::from_fn(SIZE[0], SIZE[1], |x, y| {
        let (across, down) = (x as f32 / SIZE[0] as f32, y as f32 / SIZE[1] as f32);
        let far = 0.62 + 0.05 * (across * 7.0).sin() + 0.02 * (across * 19.0).sin();
        let near = 0.78 + 0.06 * (across * 5.0 + 2.0).sin();
        let sun = ((across - 0.68) * 1.5).hypot(down - 0.55);
        let mix = |a: [f32; 3], b: [f32; 3], at: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * at.clamp(0.0, 1.0));
        let shade = if down > near {
            [28.0, 32.0, 44.0]
        } else if down > far {
            [70.0, 60.0, 84.0]
        } else if sun < 0.09 {
            [255.0, 236.0, 190.0]
        } else {
            mix([36.0, 52.0, 104.0], [246.0, 150.0, 84.0], down / 0.6)
        };
        image::Rgb(shade.map(|part| part as u8))
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    let _ = picture.write_to(&mut bytes, image::ImageFormat::Jpeg);
    crate::photo::attached(name.into(), bytes.into_inner().into())
}

fn photos(app: &mut App, able: bool) {
    sample_model(app);
    sample_facts(app);
    let Some(first) = app.state.read().catalog.first().cloned() else {
        return;
    };
    let eyes = able.then(|| crate::models::sight::EyesFile { file: "mmproj-Q8_0.gguf".into(), size: 445_000_000 });
    app.hub.preview(&first.repo, RepoFacts { eyes, context_length: Some(8192), ..RepoFacts::default() });
}

fn sample_facts(app: &mut App) {
    let Some(first) = app.state.read().catalog.first().cloned() else {
        return;
    };
    app.hub.preview(
        &first.repo,
        RepoFacts {
            maker: "HuggingFaceTB".into(),
            base_model: Some("HuggingFaceTB/SmolLM2-135M-Instruct".into()),
            license: Some("apache-2.0".into()),
            architecture: Some("llama".into()),
            context_length: Some(8192),
            downloads: 12_400,
            likes: 31,
            updated: Some("2024-11-01".into()),
            languages: vec!["en".into()],
            task: Some("text-generation".into()),
            tool_calling: Some(false),
            ..RepoFacts::default()
        },
    );
}

fn browsing(app: &mut App) {
    conversation(app);
    let step = |label: &str, detail: &str| AgentStep::finished(StepKind::Web, label, Some(detail.into()), true, Some(900));
    app.chat.messages[0].body = "Book an eye test for Sara Khan on 12 January".into();
    let message = &mut app.chat.messages[1];
    message.blocks.clear();
    message.body.clear();
    message.streaming = true;
    message.steps = vec![step("Opened clinic.example", "Harbour Clinic"), step("Read the free times", "3 on 12 January")];
    message.steps.push(AgentStep::running(StepKind::Web, "Filling in the form on clinic.example", None));
}

fn page(shown: Option<bool>, held: bool) {
    crate::browse::change(|view| {
        view.live = true;
        view.shown = shown;
        view.busy = !held;
        (view.held, view.yours) = (held, held);
        view.url = "https://www.clinic.example/book".into();
        view.title = "Harbour Clinic: book a visit".into();
        view.doing = if held { String::new() } else { "Filling in the form on clinic.example".into() };
        view.tabs = ["Harbour Clinic", "Free times in January", "How to find us"].map(String::from).to_vec();
        view.tab = 0;
    });
}

fn asks(app: &mut App, ask: crate::tools::Approval) {
    conversation(app);
    if let Some(message) = app.chat.messages.last_mut() {
        message.streaming = true;
        message.body.clear();
        message.blocks.clear();
        message.ask = Some(ask);
    }
}

fn steered(app: &mut App) {
    conversation(app);
    let step = |label: &str, detail: &str| AgentStep::finished(StepKind::Tool, label, Some(detail.into()), true, Some(1_400));
    app.chat.messages[0].body = "Send the March invoice to Sara".into();
    let message = &mut app.chat.messages[1];
    message.blocks.clear();
    message.body = "The March invoice went to Omar, with the file attached.".into();
    message.steps = vec![
        step("Found invoice.pdf", "Documents"),
        step("Opened Mail", "A new message to Sara"),
        AgentStep::finished(StepKind::Said, "No, to Omar. Sara has it already", None, true, None),
        step("Changed the address to Omar", "Mail"),
    ];
}

fn tried(app: &mut App) {
    use crate::files::{Copied, Differs, What};
    let one = |path: &str, what, clash| Differs { path: path.into(), what, clash };
    let files = vec![
        one("css/site.css", What::Changed, false),
        one("index.html", What::Changed, true),
        one("menu/winter.html", What::Made, false),
        one("old/summer.html", What::Removed, false),
    ];
    let message = &mut app.chat.messages[1];
    message.body = "The winter menu works in a copy of your site, and every link opens. Nothing in the real folder has changed yet.".into();
    message.blocks = vec![UiBlock::Trial { name: "Website".into(), from: "Documents/Website".into(), files: files.clone(), over: false }];
    app.bench.differs.insert("Website".into(), files);
    app.bench.shelf = crate::bench::Shelf {
        notes: "Found: the menu is built from menu/*.html\nDecided: keep the old colours, only add a winter page\nDid not work: the slideshow, it needs a newer browser".into(),
        files: vec![("drafts".into(), true, 18_400), ("winter-menu.txt".into(), false, 2_130)],
        copies: vec![Copied { name: "Website".into(), from: "Documents/Website".into(), ..Copied::default() }],
        results: 3,
        size: 4_820_000,
    };
}

fn conversation(app: &mut App) {
    sample_model(app);
    let step = |kind, label: &str, detail: &str| AgentStep::finished(kind, label, Some(detail.into()), true, Some(420));
    app.chat.messages = vec![
        Message {
            id: 1,
            user: true,
            body: "How is my device doing, and what should I do this week?".into(),
            time: "09:41".into(),
            ..Message::default()
        },
        Message {
            id: 2,
            body: "Your device has **plenty of headroom** for a local model.\n\n\
                   - Keep the model loaded while you work.\n\
                   - Use `/device` any time for a fresh reading."
                .into(),
            time: "09:41".into(),
            model_tag: Some("SmolLM2".into()),
            speed_tag: Some("38.2 tok/s".into()),
            steps: vec![
                step(StepKind::Tool, "Read device status", "On-device tool"),
                step(StepKind::Generate, "Response complete", "164 tokens"),
            ],
            blocks: vec![
                UiBlock::Metrics {
                    title: "This device".into(),
                    items: vec![
                        MetricItem {
                            label: "Memory".into(),
                            value: "16 GB".into(),
                            hint: None,
                            accent: true,
                        },
                        MetricItem {
                            label: "Free disk".into(),
                            value: "128 GB".into(),
                            hint: None,
                            accent: false,
                        },
                    ],
                },
                UiBlock::Chart {
                    title: "Focus hours".into(),
                    unit: "h".into(),
                    bars: [("Mon", 3.0), ("Tue", 4.5), ("Wed", 2.0)]
                        .map(|(label, value)| ChartBar {
                            label: label.into(),
                            value,
                        })
                        .to_vec(),
                },
                UiBlock::Checklist {
                    title: "This week".into(),
                    items: [
                        ("a", "Block two deep-work mornings", true),
                        ("b", "Ship the desktop build", false),
                    ]
                    .map(|(id, label, done)| ChecklistItem {
                        id: id.into(),
                        label: label.into(),
                        done,
                    })
                    .to_vec(),
                },
            ],
            ..Message::default()
        },
    ];
}

fn near(chat: &crate::state::ChatSession) -> crate::meaning::Found {
    crate::meaning::Found {
        chat: chat.id.clone(),
        title: chat.title.clone(),
        at: chat.updated_at,
        text: "We agreed to fly to Lisbon on 14 May and stay near the river".into(),
        score: 0.8,
    }
}
