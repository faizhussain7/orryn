use crate::page;

fn page(body: &str) -> String {
    format!("```html\n<!doctype html><html><head><title>T</title></head><body>{body}</body></html>\n```")
}

#[test]
fn what_a_bad_page_is_caught_for() {
    let cases: &[(&str, &str, &str)] = &[
        ("Make a to-do list", "<ul></ul><script>localStorage.x=1</script>", "localstorage"),
        ("Make a to-do list", "<ul></ul>", "input"),
        ("Show my battery in a page", "<div id=b>87%</div>", "device"),
        ("Show my calendar in a page", "<div>Meeting 10:00</div>", "calendar"),
        ("Make a page with my storage", "<p>Simulated data: 64 GB</p>", "device"),
    ];
    for (prompt, body, word) in cases {
        let fault = page::fault(prompt, &page(body)).unwrap_or_else(|| panic!("not caught: {prompt} / {body}"));
        assert!(fault.to_lowercase().contains(word), "{prompt}: {fault}");
        assert!(fault.ends_with(page::WHOLE));
    }
}

#[test]
fn what_a_good_page_is_left_alone_for() {
    let cases: &[(&str, &str)] = &[
        ("Make a to-do list", "<input id=t><button>Add</button><ul></ul><script>window.orryn.save('a',1)</script>"),
        ("Show my battery in a page", "<div id=b></div><script>window.orryn.device().then(d=>b.textContent=d.battery)</script>"),
        ("Show my next 7 days of calendar events", "<ul id=e></ul><script>window.orryn.calendar(7).then(c=>c.events)</script>"),
        ("Make a page that says hello", "<h1>Hello</h1>"),
        ("Make a countdown timer", "<button>Start</button><script>setInterval(()=>{},1000)</script>"),
    ];
    for (prompt, body) in cases {
        assert!(page::fault(prompt, &page(body)).is_none(), "{prompt}: {:?}", page::fault(prompt, &page(body)));
    }
}

#[test]
fn every_starter_page_passes_its_own_checks() {
    for prompt in [
        "Make a countdown timer with start, pause and reset",
        "Make a simple calculator",
        "Make a to-do list I can add to",
    ] {
        let start = page::starter(prompt).unwrap_or_else(|| panic!("no starter for {prompt}"));
        assert!(page::fault(prompt, &format!("```html\n{start}\n```")).is_none(), "{prompt}");
    }
}

#[test]
fn the_page_document_carries_what_every_platform_needs() {
    let document = page::document("<h1>Hi</h1>", true, false, "{}");
    for need in [
        "viewport-fit=cover",
        "Content-Security-Policy",
        "__orrynMode",
        "__orrynTweak",
        "__orrynStatus",
        "orryn",
        "<h1>Hi</h1>",
    ] {
        assert!(document.contains(need), "missing {need}");
    }
}

#[test]
fn the_page_policy_blocks_the_network_and_other_frames() {
    for need in ["default-src 'none'", "frame-src 'none'", "form-action 'none'", "base-uri 'none'"] {
        assert!(page::POLICY.contains(need), "{need}");
    }
    assert!(!page::POLICY.contains("http"));
}

#[test]
fn the_page_runtime_is_valid_javascript() {
    let Ok(node) = std::process::Command::new("node").arg("--version").output() else {
        eprintln!("node is not installed, so the page runtime was not checked");
        return;
    };
    assert!(node.status.success());
    let path = std::env::temp_dir().join(format!("orryn-runtime-{}.js", std::process::id()));
    let source = include_str!("../page/runtime.js")
        .replace("__DRAFT__", "false")
        .replace("__OFFSET__", "0");
    std::fs::write(&path, source).unwrap();
    let out = std::process::Command::new("node").arg("--check").arg(&path).output().unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
