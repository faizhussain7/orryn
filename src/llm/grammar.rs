//! Writes a grammar for the tool calls of one model, in the format its template uses, from the
//! schemas of the tools it was given. It only starts working once the model opens a call, so it
//! never pushes the model towards calling a tool.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::template::{Calls, Style};

/// More required values than this are not worth listing in every order.
const ORDERED: usize = 3;

const COMMON: &str = r#"ws ::= [ \t\n]{0,16}
integer ::= "-"? [0-9]{1,16}
number ::= integer ("." [0-9]{1,16})? ([eE] [-+]? [0-9]{1,3})?
boolean ::= "true" | "false"
json-string ::= "\"" ([^"\\\x7F\x00-\x1F] | "\\" (["\\bfnrt/] | "u" [0-9a-fA-F]{4}))* "\""
json-object ::= "{" ws (json-pair (ws "," ws json-pair)*)? ws "}"
json-pair ::= json-string ws ":" ws json-value
json-array ::= "[" ws (json-value (ws "," ws json-value)*)? ws "]"
json-value ::= json-object | json-array | json-string | number | boolean | "null"
"#;

pub fn tool_calls(calls: &Calls, tools: &[Value]) -> Option<String> {
    let mut book = Book {
        calls,
        rules: Vec::new(),
    };
    let mut names = Vec::new();
    for tool in tools {
        let Some(name) = tool["function"]["name"].as_str().filter(|name| plain(name)) else {
            continue;
        };
        let args = book.arguments(&tool["function"]["parameters"]);
        let body = match calls.style {
            Style::Json => format!(
                "{} {} {} ws \"}}\"",
                quoted(&calls.before, name),
                loose(&calls.between),
                args
            ),
            Style::Named => format!("{} {} {args}", quoted(&calls.before, name), loose(&calls.between)),
            Style::Braced => format!("{} {args}", quoted(&calls.before, name)),
            Style::Tagged => format!(
                "{} {args} \"</function>\"",
                quoted(&calls.before, &format!("{name}>"))
            ),
        };
        names.push(book.rule(body));
    }
    if names.is_empty() {
        return None;
    }
    let close = match calls.close.as_str() {
        "" => "ws".to_string(),
        close => format!("ws {} ws", literal(close)),
    };
    let mut text = format!(
        "root ::= call+\ncall ::= {} ({}) {close}\n{COMMON}",
        literal(&calls.open),
        names.join(" | "),
    );
    match calls.style {
        Style::Braced => {
            let quote = literal(&calls.quote);
            let first = calls.quote.chars().next()?;
            let mut others = calls.quote.chars().skip(1);
            let inside = match others.next() {
                Some(second) => format!("[^{}] | {} [^{}]", class(first), literal(&first.to_string()), class(second)),
                None => format!("[^{}]", class(first)),
            };
            text.push_str(&format!("own-string ::= {quote} ({inside})* {quote}\n"));
        }
        Style::Tagged => text.push_str(
            "raw ::= ([^<] | \"<\" [^/<] | \"</\" [^p] | \"</p\" [^a] | \"</pa\" [^r])*\n",
        ),
        Style::Json | Style::Named => {}
    }
    for (at, rule) in book.rules.iter().enumerate() {
        text.push_str(&format!("r{at} ::= {rule}\n"));
    }
    Some(text)
}

struct Book<'a> {
    calls: &'a Calls,
    rules: Vec<String>,
}

impl Book<'_> {
    fn rule(&mut self, body: String) -> String {
        let at = self.rules.iter().position(|known| *known == body).unwrap_or_else(|| {
            self.rules.push(body);
            self.rules.len() - 1
        });
        format!("r{at}")
    }

    fn arguments(&mut self, schema: &Value) -> String {
        if self.calls.style != Style::Tagged {
            return self.object(schema);
        }
        let pairs = self.pairs(schema, |book, key, spec| {
            format!(
                "{} {} {} ws",
                literal(&format!("<parameter={key}>")),
                book.raw(spec),
                literal("</parameter>")
            )
        });
        let body = arranged(&pairs, "");
        self.rule(format!("ws {body}"))
    }

    fn object(&mut self, schema: &Value) -> String {
        if schema["properties"].as_object().is_none_or(Map::is_empty) {
            return "json-object".into();
        }
        let bare = self.calls.style == Style::Braced;
        let pairs = self.pairs(schema, |book, key, spec| {
            let key = if bare { literal(key) } else { literal(&format!("\"{key}\"")) };
            format!("{key} ws \":\" ws {}", book.value(spec))
        });
        let body = arranged(&pairs, " ws \",\" ws ");
        self.rule(format!("\"{{\" ws {body} ws \"}}\""))
    }

    fn pairs(
        &mut self,
        schema: &Value,
        write: impl Fn(&mut Self, &str, &Value) -> String,
    ) -> Pairs {
        let required: BTreeSet<&str> =
            schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mut pairs = Pairs::default();
        for (key, spec) in schema["properties"].as_object().into_iter().flatten() {
            if !plain(key) {
                continue;
            }
            let body = write(self, key, spec);
            let rule = self.rule(body);
            if required.contains(key.as_str()) {
                pairs.needed.push(rule);
            } else {
                pairs.optional.push(rule);
            }
        }
        pairs
    }

    fn value(&mut self, spec: &Value) -> String {
        let own = if self.calls.style == Style::Braced { "own-string" } else { "json-string" };
        if let Some(choices) = spec["enum"].as_array() {
            let quote = self.calls.quote.clone();
            let choices: Vec<String> = choices
                .iter()
                .filter_map(Value::as_str)
                .map(|choice| literal(&format!("{quote}{choice}{quote}")))
                .collect();
            return self.rule(choices.join(" | "));
        }
        match spec["type"].as_str() {
            Some("integer") => "integer".into(),
            Some("number") => "number".into(),
            Some("boolean") => "boolean".into(),
            Some("array") => {
                let item = self.value(&spec["items"]);
                self.rule(format!("\"[\" ws ({item} (ws \",\" ws {item})*)? ws \"]\""))
            }
            Some("object") => self.object(spec),
            _ => own.into(),
        }
    }

    /// A value written between tags, with nothing around text.
    fn raw(&mut self, spec: &Value) -> String {
        if let Some(choices) = spec["enum"].as_array() {
            let choices: Vec<String> =
                choices.iter().filter_map(Value::as_str).map(literal).collect();
            return self.rule(format!("ws ({}) ws", choices.join(" | ")));
        }
        match spec["type"].as_str() {
            Some("integer") => "ws integer ws".into(),
            Some("number") => "ws number ws".into(),
            Some("boolean") => "ws (boolean | \"True\" | \"False\") ws".into(),
            Some("array") => "ws json-array ws".into(),
            Some("object") => "ws json-object ws".into(),
            _ => "raw".into(),
        }
    }
}

#[derive(Default)]
struct Pairs {
    needed: Vec<String>,
    optional: Vec<String>,
}

/// Every needed pair once and in any order, with optional ones anywhere between them.
fn arranged(pairs: &Pairs, between: &str) -> String {
    let any = |rules: &[String]| format!("({})", rules.join(" | "));
    if pairs.needed.is_empty() || pairs.needed.len() > ORDERED {
        let all: Vec<String> = pairs.needed.iter().chain(&pairs.optional).cloned().collect();
        let one = any(&all);
        return format!("({one} ({between} {one})*)?");
    }
    let (first, later) = if pairs.optional.is_empty() {
        (String::new(), String::new())
    } else {
        let one = any(&pairs.optional);
        (format!("({one}{between})* "), format!(" ({between} {one})*"))
    };
    let orders: Vec<String> = orders(&pairs.needed)
        .iter()
        .map(|order| format!("{first}{}{later}", order.join(&format!("{later} {between} "))))
        .collect();
    format!("({})", orders.join(" | "))
}

fn orders(items: &[String]) -> Vec<Vec<String>> {
    if items.len() < 2 {
        return vec![items.to_vec()];
    }
    (0..items.len())
        .flat_map(|at| {
            let mut rest = items.to_vec();
            let first = rest.remove(at);
            orders(&rest).into_iter().map(move |mut order| {
                order.insert(0, first.clone());
                order
            })
        })
        .collect()
}

fn plain(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn literal(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!("\"{text}\"")
}

/// The learned text before a name, with its spaces made optional, and then the name.
fn quoted(before: &str, name: &str) -> String {
    format!("{} {}", loose(before), literal(name))
}

fn loose(text: &str) -> String {
    let words: Vec<String> = text.split_whitespace().map(literal).collect();
    match words.is_empty() {
        true => "ws".into(),
        false => format!("ws {}{}", words.join(" ws "), if text.ends_with(char::is_whitespace) { " ws" } else { "" }),
    }
}

fn class(c: char) -> String {
    match c {
        '\\' | ']' | '[' | '^' | '-' => format!("\\{c}"),
        c => c.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn shape(style: Style) -> Calls {
        let (before, between, quote) = match style {
            Style::Json => ("\n{\"name\": \"", "\", \"arguments\": ", "\""),
            Style::Named => ("", "[ARGS]", "\""),
            Style::Braced => ("call:", "", "<|\"|>"),
            Style::Tagged => ("\n<function=", "", ""),
        };
        Calls {
            style,
            open: "<tool_call>".into(),
            close: "</tool_call>".into(),
            before: before.into(),
            between: between.into(),
            quote: quote.into(),
        }
    }

    /// Every rule a grammar uses has to exist, or llama.cpp refuses the whole grammar.
    fn missing(text: &str) -> Vec<String> {
        let mut known = BTreeSet::new();
        let mut used = BTreeSet::new();
        for line in text.lines() {
            let (name, body) = line.split_once(" ::= ").unwrap();
            known.insert(name.to_string());
            let (mut quoted, mut set, mut escaped, mut word) = (false, false, false, String::new());
            for c in body.chars().chain([' ']) {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if quoted {
                    quoted = c != '"';
                } else if set {
                    set = c != ']';
                } else if c.is_ascii_alphanumeric() || c == '-' {
                    word.push(c);
                } else {
                    if word.starts_with(|c: char| c.is_ascii_lowercase()) {
                        used.insert(std::mem::take(&mut word));
                    }
                    word.clear();
                    quoted = c == '"';
                    set = c == '[';
                }
            }
            assert!(!quoted && !set, "{line}");
        }
        used.difference(&known).cloned().collect()
    }

    #[test]
    fn every_real_tool_gets_a_whole_grammar_in_every_style() {
        let tools = crate::tools::openai_tool_schemas(true, true);
        for style in [Style::Json, Style::Named, Style::Braced, Style::Tagged] {
            let text = tool_calls(&shape(style), &tools).unwrap();
            assert_eq!(missing(&text), Vec::<String>::new(), "{style:?}\n{text}");
            for tool in &tools {
                assert!(text.contains(tool["function"]["name"].as_str().unwrap()), "{style:?}");
            }
        }
    }

    #[test]
    fn values_keep_to_the_type_the_tool_asked_for() {
        let tools = [json!({"function": {"name": "press", "parameters": {
            "type": "object",
            "properties": {"key": {"type": "string", "enum": ["back", "enter"]}, "times": {"type": "integer"}},
            "required": ["key"],
        }}})];
        let text = tool_calls(&shape(Style::Json), &tools).unwrap();
        assert!(text.contains(r#""\"back\"" | "\"enter\"""#), "{text}");
        assert!(text.contains(r#""\"times\"" ws ":" ws integer"#), "{text}");
        let text = tool_calls(&shape(Style::Braced), &tools).unwrap();
        assert!(text.contains(r#""<|\"|>back<|\"|>""#), "{text}");
    }

    #[test]
    fn needed_values_may_come_in_any_order() {
        let pairs = Pairs {
            needed: vec!["a".into(), "b".into()],
            optional: Vec::new(),
        };
        assert_eq!(arranged(&pairs, " \",\" "), "(a  \",\"  b | b  \",\"  a)");
    }

    #[test]
    fn only_tools_with_plain_names_are_listed() {
        let tools = [json!({"function": {"name": "browse"}}), json!({"function": {"name": "bad name\""}})];
        let text = tool_calls(&shape(Style::Json), &tools).unwrap();
        assert!(text.contains("browse") && !text.contains("bad name"));
        assert!(tool_calls(&shape(Style::Json), &[]).is_none());
    }
}
