use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use rquickjs::context::EvalOptions;
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Function, Promise, Runtime};
use serde::Serialize;
use serde_json::{Value, json};

const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));
const MEMORY: usize = if PHONE { 48 << 20 } else { 128 << 20 };
const DEPTH: usize = 512 << 10;
const STACK: usize = 4 << 20;
const TIME: Duration = Duration::from_secs(if PHONE { 20 } else { 10 });
const PRINTED: usize = if PHONE { 12_000 } else { 40_000 };
const NAME: &str = "program";
const SETUP: &str = include_str!("setup.js");

pub type Answer = Result<Value, String>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tool {
    pub name: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Ran {
    pub printed: String,
    pub problem: Option<String>,
}

struct Call {
    name: String,
    arguments: Value,
    reply: mpsc::Sender<Answer>,
}

#[derive(Default)]
struct Page {
    text: String,
    letters: usize,
    cut: bool,
}

impl Page {
    fn write(&mut self, line: &str) {
        let room = PRINTED - self.letters;
        let kept: String = line.chars().take(room).collect();
        self.cut |= kept.len() < line.len();
        self.letters += kept.chars().count();
        self.text.push_str(&kept);
        if self.letters < PRINTED {
            self.letters += 1;
            self.text.push('\n');
        }
    }
}

struct Clock {
    start: Instant,
    waited: AtomicU64,
}

impl Clock {
    fn late(&self) -> bool {
        self.start.elapsed().saturating_sub(Duration::from_millis(self.waited.load(Ordering::Relaxed))) > TIME
    }

    fn waiting<T>(&self, wait: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let out = wait();
        self.waited.fetch_add(start.elapsed().as_millis() as u64, Ordering::Relaxed);
        out
    }
}

pub fn run(
    code: &str,
    tools: &[Tool],
    stopped: impl Fn() -> bool + Clone + Send + 'static,
    mut serve: impl FnMut(&str, Value) -> Answer,
) -> Ran {
    let page = Arc::new(Mutex::new(Page::default()));
    let (calls, called) = mpsc::channel::<Call>();
    let problem = std::thread::scope(|scope| {
        let paper = page.clone();
        let inside = std::thread::Builder::new()
            .name("orryn-program".into())
            .stack_size(STACK)
            .spawn_scoped(scope, move || play(code, tools, stopped, calls, paper));
        let Ok(inside) = inside else {
            return Some("It could not start".to_string());
        };
        for call in called {
            let answer = serve(&call.name, call.arguments);
            let _ = call.reply.send(answer);
        }
        inside.join().unwrap_or_else(|_| Some("It stopped working".into()))
    });
    let mut page = std::mem::take(&mut *page.lock());
    if page.cut {
        page.text.push_str("\n[The rest was left out. Print less.]");
    }
    Ran { printed: page.text.trim_end().to_string(), problem }
}

fn play(
    code: &str,
    tools: &[Tool],
    stopped: impl Fn() -> bool + Clone + Send + 'static,
    calls: mpsc::Sender<Call>,
    page: Arc<Mutex<Page>>,
) -> Option<String> {
    let clock = Arc::new(Clock { start: Instant::now(), waited: AtomicU64::new(0) });
    let ready = Runtime::new().and_then(|runtime| Ok((Context::full(&runtime)?, runtime)));
    let (context, runtime) = match ready {
        Ok(ready) => ready,
        Err(problem) => return Some(problem.to_string()),
    };
    runtime.set_memory_limit(MEMORY);
    runtime.set_max_stack_size(DEPTH);
    let (ending, watched) = (stopped.clone(), clock.clone());
    runtime.set_interrupt_handler(Some(Box::new(move || ending() || watched.late())));
    let time = clock.clone();
    let call = move |name: String, arguments: String| {
        let arguments = serde_json::from_str(&arguments).unwrap_or_default();
        let (reply, answer) = mpsc::channel();
        let asked = calls.send(Call { name, arguments, reply });
        let answer = time.waiting(|| asked.ok().and_then(|()| answer.recv().ok()));
        match answer.unwrap_or_else(|| Err("It was stopped".into())) {
            Ok(value) => json!({ "value": value }).to_string(),
            Err(problem) => json!({ "problem": problem }).to_string(),
        }
    };
    let write = move |line: String| page.lock().write(&line);
    let problem = context.with(|ctx| match steps(&ctx, code, tools, call, write).catch(&ctx) {
        Ok(()) => None,
        Err(problem) => Some(told(&problem)),
    });
    match problem {
        Some(_) if stopped() => Some("It was stopped".into()),
        Some(_) if clock.late() => Some(format!("It worked for more than {} seconds without an end and was stopped", TIME.as_secs())),
        problem => problem,
    }
}

fn steps<'js>(
    ctx: &Ctx<'js>,
    code: &str,
    tools: &[Tool],
    call: impl Fn(String, String) -> String + 'static,
    write: impl Fn(String) + 'static,
) -> rquickjs::Result<()> {
    let (call, write) = (Function::new(ctx.clone(), call)?, Function::new(ctx.clone(), write)?);
    let setup: Function = ctx.eval(SETUP)?;
    setup.call::<_, ()>((call, write, json!(tools).to_string()))?;
    let mut options = EvalOptions::default();
    options.filename = Some(NAME.into());
    let whole = format!("(async()=>{{{}\n}})().then((end)=>{{if(end!==undefined&&end!==null)print(end)}})", bare(code));
    let end: Promise = ctx.eval_with_options(whole, options)?;
    end.finish()
}

fn bare(code: &str) -> &str {
    let code = code.trim();
    let Some(inside) = code.strip_prefix("```").and_then(|code| code.strip_suffix("```")) else {
        return code;
    };
    inside.split_once('\n').map_or(inside, |(_, code)| code)
}

fn told(problem: &CaughtError) -> String {
    let exception = match problem {
        CaughtError::Exception(exception) => exception,
        CaughtError::Error(rquickjs::Error::WouldBlock) => return "It waits for something that never comes".into(),
        other => return other.to_string(),
    };
    let name: String = exception.get("name").unwrap_or_else(|_| "Error".into());
    let line = exception.stack().and_then(|stack| {
        let (_, at) = stack.split_once(&format!("{NAME}:"))?;
        at.split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok()
    });
    let place = line.map(|line| format!(" (line {line})")).unwrap_or_default();
    format!("{name}: {}{place}", exception.message().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, fields: &[&str]) -> Tool {
        Tool { name: name.into(), fields: fields.iter().map(|field| field.to_string()).collect() }
    }

    fn ran(code: &str) -> Ran {
        let tools = [tool("double", &["number", "note"]), tool("fail", &[])];
        run(code, &tools, || false, |name, given| match name {
            "double" => given["number"].as_f64().map(|n| json!({ "twice": n * 2.0, "note": given["note"] })).ok_or("It needs a number".into()),
            _ => Err("This one never works".into()),
        })
    }

    #[test]
    fn a_program_calls_tools_and_prints_what_it_worked_out() {
        for (code, printed) in [
            ("print(1 + 1)", "2"),
            ("return [1, 2].map((n) => n * 3)", "[\n 3,\n 6\n]"),
            ("let sum = 0; for (const n of [1, 2, 3]) sum += double({ number: n }).twice; print('Sum', sum)", "Sum 12"),
            ("console.log((await double(4, 'x')).note, tools.double(1).twice)", "x 2"),
            ("const all = await Promise.all([1, 2].map((number) => double({ number }))); print(all.length)", "2"),
            ("try { fail() } catch (e) { print(e.message) }", "This one never works"),
            ("```js\nprint('fenced')\n```", "fenced"),
            ("print(new Set([1]), undefined, null, 5n)", "[\n 1\n] undefined null 5"),
        ] {
            assert_eq!(ran(code), Ran { printed: printed.into(), problem: None }, "{code}");
        }
    }

    #[test]
    fn a_mistake_is_told_with_its_line_and_keeps_what_was_printed() {
        for (code, problem) in [
            ("print('a')\nnothing()", "ReferenceError: nothing is not defined (line 2)"),
            ("print('a')\n\nfail()", "Error: This one never works"),
            ("print('a')\nawait new Promise(() => {})", "It waits for something that never comes"),
        ] {
            let end = ran(code);
            assert_eq!(end.printed, "a", "{code}");
            assert!(end.problem.as_deref().is_some_and(|told| told.starts_with(problem)), "{code}: {end:?}");
        }
        let broken = ran("print('a')\nlet = = 3").problem.unwrap();
        assert!(broken.contains("SyntaxError") && broken.contains("line 2"), "{broken}");
    }

    #[test]
    fn a_program_reaches_nothing_but_its_tools() {
        for name in ["require", "process", "fetch", "XMLHttpRequest", "std", "os", "Deno", "setTimeout", "WebSocket"] {
            assert_eq!(ran(&format!("print(typeof {name})")).printed, "undefined", "{name}");
        }
        assert!(ran("await import('os')").problem.is_some());
    }

    #[test]
    fn a_program_that_never_ends_or_fills_the_memory_is_stopped() {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = stop.clone();
        let start = Instant::now();
        let end = run("while (true) { try { double(1) } catch {} }", &[tool("double", &["number"])], move || seen.load(Ordering::Relaxed), |_, _| {
            stop.store(true, Ordering::Relaxed);
            Err("It was stopped".into())
        });
        assert_eq!(end.problem.as_deref(), Some("It was stopped"));
        assert!(start.elapsed() < Duration::from_secs(5));
        let full = ran("const all = []; while (true) all.push(new Array(100000).fill('x'.repeat(10)))").problem.unwrap();
        assert!(full.contains("memory") || full.contains("without an end"), "{full}");
        assert!(ran("const deep = () => deep() + 1; deep()").problem.is_some());
        let much = ran("for (let n = 0; n < 100000; n++) print('line', n)");
        assert!(much.printed.ends_with("Print less.]") && much.printed.chars().count() < PRINTED + 100);
    }
}
