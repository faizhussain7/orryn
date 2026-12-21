use serde_json::Value;

pub const TRIGGER: &str = "[\\s\\S]*?(<tool_call>)[\\s\\S]*";

pub fn tool_calls(tools: &[Value]) -> Option<String> {
    let names: Vec<String> = tools
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str())
        .filter(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
        .map(|name| format!("\"\\\"{name}\\\"\""))
        .collect();
    if names.is_empty() {
        return None;
    }
    Some(format!(
        r#"root ::= call+
call ::= "<tool_call>" ws "{{" ws "\"name\"" ws ":" ws name ws "," ws "\"arguments\"" ws ":" ws object ws "}}" ws "</tool_call>" ws
name ::= {names}
object ::= "{{" ws (pair (ws "," ws pair)*)? ws "}}"
pair ::= string ws ":" ws value
value ::= object | array | string | number | "true" | "false" | "null"
array ::= "[" ws (value (ws "," ws value)*)? ws "]"
string ::= "\"" ([^"\\\x7F\x00-\x1F] | "\\" ["\\bfnrt/] | "\\u" [0-9a-fA-F] [0-9a-fA-F] [0-9a-fA-F] [0-9a-fA-F])* "\""
number ::= "-"? [0-9]+ ("." [0-9]+)? ([eE] [-+]? [0-9]+)?
ws ::= [ \n]*
"#,
        names = names.join(" | ")
    ))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::tool_calls;

    #[test]
    fn lists_only_the_tools_it_was_given() {
        let tools = vec![
            json!({"function": {"name": "browse"}}),
            json!({"function": {"name": "bad name\""}}),
        ];
        let text = tool_calls(&tools).unwrap();
        assert!(text.contains("name ::= \"\\\"browse\\\"\"\n"));
        assert!(!text.contains("bad name"));
        assert!(tool_calls(&[]).is_none());
    }
}
