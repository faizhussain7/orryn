use hf_chat_template::{ChatTemplate, Content, Message, RenderInput};
use serde_json::{Map, Value, json};

use super::{ChatMsg, ToolCallRecord};
use crate::reasoning;

const THOUGHT: &str = "qthoughtq";
const SAID: &str = "qsaidq";
const TOOL: &str = "qtoolq";
const WORD: &str = "qwordq";
const LONGEST_MARK: usize = 40;

pub struct Template {
    jinja: Option<ChatTemplate>,
    bos: String,
    eos: String,
    typed: bool,
    pub profile: Profile,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub thoughts: Thoughts,
    pub tools: bool,
    pub switch_moves_start: bool,
    pub calls: Option<Calls>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thoughts {
    pub open: String,
    pub close: String,
    pub leave: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Json,
    Named,
    Braced,
    Tagged,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Calls {
    pub style: Style,
    pub open: String,
    pub close: String,
    pub before: String,
    pub between: String,
    pub quote: String,
}

impl Calls {
    pub fn plain() -> Self {
        Self {
            style: Style::Json,
            open: "<tool_call>".into(),
            close: "</tool_call>".into(),
            before: "\n{\"name\": \"".into(),
            between: "\", \"arguments\": ".into(),
            quote: "\"".into(),
        }
    }
}

impl Default for Thoughts {
    fn default() -> Self {
        Self {
            open: "<think>".into(),
            close: "</think>".into(),
            leave: "\n</think>\n\n".into(),
        }
    }
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            thoughts: Thoughts::default(),
            tools: false,
            switch_moves_start: false,
            calls: None,
        }
    }
}

impl Template {
    pub fn new(source: Option<&str>, bos: String, eos: String) -> Self {
        let mut template = Self {
            jinja: source.and_then(|source| ChatTemplate::from_str(source).ok()),
            bos,
            eos,
            typed: false,
            profile: Profile::default(),
        };
        if !template.hears() {
            template.typed = true;
            template.typed = template.hears();
        }
        template.profile = template.learn();
        template
    }

    fn hears(&self) -> bool {
        self.fill(&[ChatMsg::user(SAID)], &[], "", false, true).is_some_and(|text| text.contains(SAID))
    }

    pub fn starts_with_bos(&self, prompt: &str) -> bool {
        !self.bos.is_empty() && prompt.starts_with(&self.bos)
    }

    pub fn render(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        system: &str,
        think: bool,
    ) -> Option<String> {
        self.fill(messages, tools, system, think, true)
    }

    pub fn begin_reply(&self, prompt: &mut String, think: bool) -> bool {
        let marks = &self.profile.thoughts;
        let opened = prompt.trim_end().ends_with(&marks.open);
        if opened && !think {
            prompt.push_str(marks.leave.trim_start());
        }
        opened && think
    }

    fn fill(
        &self,
        messages: &[ChatMsg],
        tools: &[Value],
        system: &str,
        think: bool,
        reply: bool,
    ) -> Option<String> {
        let mut filled: Vec<Message> = Vec::with_capacity(messages.len() + 1);
        if !system.is_empty() {
            filled.push(Message::system(system.to_string()));
        }
        filled.extend(messages.iter().map(message));
        if self.typed {
            for message in &mut filled {
                if let Some(Content::Text(text)) = &message.content {
                    message.content = Some(Content::Parts(vec![json!({ "type": "text", "text": text })]));
                }
            }
        }
        let mut extra = Map::new();
        extra.insert("enable_thinking".into(), think.into());
        for (key, token) in [("bos_token", &self.bos), ("eos_token", &self.eos)] {
            if !token.is_empty() {
                extra.insert(key.into(), token.as_str().into());
            }
        }
        self.jinja
            .as_ref()?
            .render(&RenderInput {
                messages: filled,
                tools: tools.to_vec(),
                documents: Vec::new(),
                add_generation_prompt: reply,
                extra,
            })
            .ok()
            .filter(|text| !text.trim().is_empty())
    }

    fn learn(&self) -> Profile {
        let ask = || ChatMsg::user("Hi");
        let tools = [json!({
            "type": "function",
            "function": {
                "name": TOOL,
                "description": "Test",
                "parameters": {
                    "type": "object",
                    "properties": { "word": { "type": "string", "description": "Word" } },
                    "required": ["word"],
                },
            },
        })];
        let replied = |thought: &str, said: &str, calls: bool| ChatMsg::Assistant {
            thought: thought.into(),
            content: said.into(),
            tool_calls: calls
                .then(|| ToolCallRecord {
                    id: "call00001".into(),
                    name: TOOL.into(),
                    arguments: json!({ "word": WORD }),
                })
                .into_iter()
                .collect(),
        };
        let result = || ChatMsg::Tool {
            call_id: "call00001".into(),
            name: TOOL.into(),
            content: "Done".into(),
        };
        let fill = |messages: &[ChatMsg], tools: &[Value]| {
            self.fill(messages, tools, "Help.", true, false)
        };

        let thoughts = fill(&[ask(), replied(THOUGHT, SAID, false)], &[])
            .and_then(|text| thoughts(&text))
            .or_else(|| {
                fill(&[ask(), replied(THOUGHT, "", true), result()], &tools)
                    .and_then(|text| thoughts(&text))
            })
            .unwrap_or_default();
        let calls = [
            fill(&[ask(), replied("", "", true), result()], &tools),
            fill(&[ask(), replied("", "", true)], &tools),
        ]
        .into_iter()
        .flatten()
        .find_map(|text| calls(&text));
        let start = |think| self.fill(&[ask()], &[], "Help.", think, true);
        let switch_moves_start = match (start(true), start(false)) {
            (Some(on), Some(off)) if on != off => {
                let shared = on.bytes().zip(off.bytes()).take_while(|(a, b)| a == b).count();
                off.find("Help.").is_some_and(|at| shared <= at)
            }
            _ => false,
        };
        Profile {
            thoughts,
            tools: self
                .fill(&[ask()], &tools, "Help.", false, true)
                .is_some_and(|text| text.contains(TOOL)),
            switch_moves_start,
            calls,
        }
    }
}

fn message(message: &ChatMsg) -> Message {
    let mut extra = Map::new();
    match message {
        ChatMsg::User { text, photos } => Message::user(super::eyes::placed(text, photos)),
        ChatMsg::Assistant {
            thought,
            content,
            tool_calls,
        } => {
            if !thought.is_empty() {
                extra.insert("reasoning_content".into(), thought.as_str().into());
            }
            let calls: Vec<Value> = tool_calls
                .iter()
                .map(|call| {
                    json!({
                        "id": call.id,
                        "type": "function",
                        "function": { "name": call.name, "arguments": call.arguments },
                    })
                })
                .collect();
            Message {
                role: "assistant".into(),
                content: (!content.is_empty() || calls.is_empty())
                    .then(|| Content::Text(content.clone())),
                tool_calls: calls,
                extra,
            }
        }
        ChatMsg::Tool {
            call_id,
            name,
            content,
        } => {
            extra.insert("name".into(), name.as_str().into());
            extra.insert("tool_call_id".into(), call_id.as_str().into());
            Message {
                role: "tool".into(),
                content: Some(Content::Text(content.clone())),
                tool_calls: Vec::new(),
                extra,
            }
        }
    }
}

fn last_mark(text: &str) -> Option<&str> {
    let text = text.trim_end();
    let from = match text.chars().last()? {
        '>' => text.rfind('<')?,
        ']' => text.rfind('[')?,
        _ => return None,
    };
    Some(&text[from..]).filter(|mark| mark.len() > 2 && mark.len() <= LONGEST_MARK)
}

fn first_mark(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let to = match text.chars().next()? {
        '<' => text.find('>')?,
        '[' => text.find(']')?,
        _ => return None,
    };
    Some(&text[..=to]).filter(|mark| mark.len() > 2 && mark.len() <= LONGEST_MARK)
}

fn thoughts(text: &str) -> Option<Thoughts> {
    let (before, after) = text.split_once(THOUGHT)?;
    let known = reasoning::MARKS.iter().find(|(open, close)| {
        before.trim_end().ends_with(open) && after.contains(close)
    });
    let (open, close) = match known {
        Some((open, close)) => (*open, *close),
        None => (last_mark(before)?, first_mark(after)?),
    };
    let end = after.find(close)? + close.len();
    let leave = match after.find(SAID) {
        Some(said) if said >= end => &after[..said],
        _ => &after[..end],
    };
    Some(Thoughts {
        open: open.into(),
        close: close.into(),
        leave: leave.into(),
    })
}

fn calls(text: &str) -> Option<Calls> {
    let word = text.find(WORD)?;
    let name = text[..word].rfind(TOOL)?;
    let (head, rest) = (&text[..name], &text[name + TOOL.len()..]);
    let gap = &rest[..word - name - TOOL.len()];
    let after = &text[word + WORD.len()..];
    let made = |style, lead: &str, between: &str, quote: &str, tail: &str| {
        let lead = head.strip_suffix(lead)?;
        let open = last_mark(lead)?;
        let from = lead.rfind(open)? + open.len();
        Some(Calls {
            style,
            open: open.into(),
            close: first_mark(tail).unwrap_or_default().into(),
            before: head[from..].into(),
            between: between.into(),
            quote: quote.into(),
        })
    };
    if head.ends_with("<function=") && gap.contains("<parameter=") {
        let (_, tail) = after.split_once("</function>")?;
        return made(Style::Tagged, "<function=", "", "", tail).filter(|c| !c.close.is_empty());
    }
    if let Some(inner) = gap.strip_prefix('{').filter(|_| head.ends_with("call:")) {
        let quote = inner.split_once(':')?.1;
        let tail = after.strip_prefix(quote)?.trim_start().strip_prefix('}')?;
        return made(Style::Braced, "call:", "", quote, tail)
            .filter(|c| !quote.is_empty() && !c.close.is_empty());
    }
    let from = gap.find('{')?;
    let between = &gap[..from];
    let mut values = serde_json::Deserializer::from_str(&rest[from..]).into_iter::<Value>();
    values.next()?.ok()?;
    let tail = &rest[from + values.byte_offset()..];
    if head.ends_with('"') && between.trim_start().starts_with('"') {
        let lead = &head[head.rfind('{')?..];
        let tail = tail.trim_start().strip_prefix('}')?;
        return made(Style::Json, lead, between, "\"", tail).filter(|c| !c.close.is_empty());
    }
    first_mark(between)?;
    let mut named = made(Style::Named, "", between, "\"", "")?;
    named.close.clear();
    Some(named)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANNEL: &str = "<|turn>system\n{% if enable_thinking %}<|think|>\n{% endif %}{% for m in messages %}{% if m.role == 'system' %}{{ m.content }}{% for tool in tools or [] %}<|tool>{{ tool.function.name }}<tool|>{% endfor %}<turn|>\n{% elif m.role == 'tool' %}<|tool_response>{{ m.content }}<tool_response|>{% elif m.role == 'assistant' %}<|turn>model\n{% if m.reasoning_content and m.tool_calls %}<|channel>thought\n{{ m.reasoning_content }}\n<channel|>{% endif %}{% for c in m.tool_calls or [] %}<|tool_call>call:{{ c.function.name }}{{ '{' }}{% for key, value in c.function.arguments | dictsort %}{{ key }}:<|\"|>{{ value }}<|\"|>{% endfor %}{{ '}' }}<tool_call|>{% endfor %}{{ m.content or '' }}{% else %}<|turn>user\n{{ m.content }}<turn|>\n{% endif %}{% endfor %}{% if add_generation_prompt %}<|turn>model\n{% endif %}";
    const TAGGED: &str = "{% for m in messages %}<|im_start|>{{ m.role }}\n{% if m.role == 'system' %}{% for tool in tools or [] %}{{ tool | tojson }}\n{% endfor %}{% endif %}{% if m.reasoning_content %}<think>\n{{ m.reasoning_content }}\n</think>\n\n{% endif %}{{ m.content or '' }}{% for c in m.tool_calls or [] %}<tool_call>\n<function={{ c.function.name }}>\n{% for key, value in c.function.arguments | dictsort %}<parameter={{ key }}>\n{{ value }}\n</parameter>\n{% endfor %}</function>\n</tool_call>{% endfor %}<|im_end|>\n{% endfor %}{% if add_generation_prompt %}<|im_start|>assistant\n{% if enable_thinking %}<think>\n{% else %}<think>\n\n</think>\n\n{% endif %}{% endif %}";
    const JSON: &str = "{%- if tools %}<|im_start|>system\n{{ messages[0].content }}\n{% for tool in tools %}{{ tool | tojson }}\n{% endfor %}<|im_end|>\n{% else %}<|im_start|>system\n{{ messages[0].content }}<|im_end|>\n{% endif %}{% for m in messages[1:] %}<|im_start|>{{ m.role }}\n{% if m.role == 'assistant' and m.reasoning_content %}<think>\n{{ m.reasoning_content }}\n</think>\n\n{% endif %}{{ m.content or '' }}{% for c in m.tool_calls or [] %}<tool_call>\n{\"name\": \"{{ c.function.name }}\", \"arguments\": {{ c.function.arguments | tojson }}}\n</tool_call>{% endfor %}<|im_end|>\n{% endfor %}{% if add_generation_prompt %}<|im_start|>assistant\n{% if not enable_thinking %}<think>\n\n</think>\n\n{% endif %}{% endif %}";
    const NAMED: &str = "{{ bos_token }}{% for m in messages %}{% if m.role == 'assistant' %}{% if m.reasoning_content %}[THINK]{{ m.reasoning_content }}[/THINK]{% endif %}{{ m.content or '' }}{% for c in m.tool_calls or [] %}[TOOL_CALLS]{{ c.function.name }}[ARGS]{{ c.function.arguments | tojson }}{% endfor %}{{ eos_token }}{% elif m.role == 'tool' %}[TOOL_RESULTS]{{ m.content }}[/TOOL_RESULTS]{% else %}[INST]{{ m.content }}[/INST]{% endif %}{% endfor %}";
    const PLAIN: &str = "{% for m in messages %}{% if m.role not in ['system', 'user', 'assistant'] %}{{ raise_exception('no') }}{% endif %}### {{ m.role }}\n{{ m.content }}\n{% endfor %}{% if add_generation_prompt %}### assistant\n{% endif %}";
    const ALWAYS: &str = "{% for m in messages %}<|{{ m.role }}|>{{ m.content }}{% endfor %}{% if add_generation_prompt %}<|assistant|><think>\n{% endif %}";

    fn template(source: &str) -> Template {
        Template::new(Some(source), "<s>".into(), "</s>".into())
    }

    #[test]
    fn a_channel_style_template_is_learned() {
        let learned = template(CHANNEL).profile;
        assert_eq!(learned.thoughts.open, "<|channel>thought");
        assert_eq!(learned.thoughts.close, "<channel|>");
        assert!(learned.tools && learned.switch_moves_start);
        let calls = learned.calls.unwrap();
        assert_eq!(calls.style, Style::Braced);
        assert_eq!((calls.open.as_str(), calls.close.as_str()), ("<|tool_call>", "<tool_call|>"));
        assert_eq!(calls.quote, "<|\"|>");
    }

    #[test]
    fn a_tagged_template_is_learned() {
        let learned = template(TAGGED).profile;
        assert_eq!(learned.thoughts.leave, "\n</think>\n\n");
        assert!(learned.tools && !learned.switch_moves_start);
        let calls = learned.calls.unwrap();
        assert_eq!(calls.style, Style::Tagged);
        assert_eq!((calls.open.as_str(), calls.close.as_str()), ("<tool_call>", "</tool_call>"));
    }

    #[test]
    fn json_and_named_templates_are_learned() {
        let calls = template(JSON).profile.calls.unwrap();
        assert_eq!(calls.style, Style::Json);
        assert_eq!(calls.before, "\n{\"name\": \"");
        assert_eq!(calls.between, "\", \"arguments\": ");
        let learned = template(NAMED).profile;
        assert_eq!(learned.thoughts.open, "[THINK]");
        assert_eq!(learned.thoughts.leave, "[/THINK]");
        assert!(!learned.tools);
        let calls = learned.calls.unwrap();
        assert_eq!((calls.style, calls.open.as_str()), (Style::Named, "[TOOL_CALLS]"));
        assert_eq!(calls.between, "[ARGS]");
    }

    #[test]
    fn a_template_that_knows_nothing_falls_back() {
        assert_eq!(template(PLAIN).profile, Profile::default());
        assert_eq!(template("{% broken").profile, Profile::default());
        assert_eq!(Template::new(None, String::new(), String::new()).profile, Profile::default());
    }

    #[test]
    fn a_template_that_wants_typed_parts_still_hears_every_word() {
        const TYPED: &str = "{% for m in messages %}{{ m.role }}: {% for part in m.content %}{% if part.type == 'text' %}{{ part.text }}{% endif %}{% endfor %}<end>\n{% endfor %}{% if add_generation_prompt %}assistant:{% endif %}";
        const EITHER: &str = "{% for m in messages %}{% if m.content is string %}[s]{{ m.content }}{% else %}[p]{{ m.content[0].text }}{% endif %}{% endfor %}";
        let talk = [ChatMsg::user("What time is it?")];
        let prompt = template(TYPED).render(&talk, &[], "Be brief.", false).unwrap();
        assert_eq!(prompt, "system: Be brief.<end>\nuser: What time is it?<end>\nassistant:");
        let prompt = template(EITHER).render(&talk, &[], "Be brief.", false).unwrap();
        assert_eq!(prompt, "[s]Be brief.[s]What time is it?");
    }

    #[test]
    fn a_switch_that_moves_the_start_of_the_prompt_is_noticed() {
        let ask = [ChatMsg::user("What time is it?")];
        for source in [CHANNEL, TAGGED, JSON, NAMED, ALWAYS] {
            let template = template(source);
            let on = template.render(&ask, &[], "Be brief.", true).unwrap();
            let off = template.render(&ask, &[], "Be brief.", false).unwrap();
            let shared = on.bytes().zip(off.bytes()).take_while(|(a, b)| a == b).count();
            let asked = on.find("What time").unwrap();
            assert_eq!(shared <= asked, template.profile.switch_moves_start, "{on}\n---\n{off}");
        }
    }

    #[test]
    fn a_reply_without_thinking_starts_past_the_thought() {
        let ask = [ChatMsg::user("Hi")];
        for source in [CHANNEL, TAGGED, JSON, ALWAYS] {
            let template = template(source);
            let mut prompt = template.render(&ask, &[], "Be brief.", false).unwrap();
            assert!(!template.begin_reply(&mut prompt, false));
            assert!(!prompt.trim_end().ends_with(&template.profile.thoughts.open), "{prompt}");
        }
        let always = template(ALWAYS);
        let mut prompt = always.render(&ask, &[], "", true).unwrap();
        assert!(always.begin_reply(&mut prompt, true));
    }
}
