//! A gather call's input as every reader takes it: the calls it holds, each by the name its tool has.
//! Some models write that name in the namespace their provider lists their tools in, as
//! `functions.files_read`; a tool's own name holds no dot.
use serde_json::Value;

pub const GATHER: &str = "gather";

pub fn without_its_namespace(tool: &str) -> &str {
    tool.strip_prefix("functions.").unwrap_or(tool)
}

pub fn calls_of(input: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let calls = input["calls"].as_array().into_iter().flatten();
    calls.map(|call| {
        let tool = call["tool"].as_str().map_or(GATHER, without_its_namespace);
        (tool, &call["input"])
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_call_is_named_as_its_tool_is_whatever_namespace_its_model_wrote_it_in() {
        let written = [
            json!({ "tool": "functions.files_read", "input": { "path": "/a" } }),
            json!({ "tool": "files_read", "input": { "path": "/b" } }),
            json!({ "tool": "functions_of_ours", "input": {} }),
            json!({ "tool": "functions.gather", "input": {} }),
            json!({ "input": {} }),
        ];
        let input = json!({ "calls": written });
        let read: Vec<_> = calls_of(&input).collect();
        let (a, b) = (json!({ "path": "/a" }), json!({ "path": "/b" }));
        let none = json!({});
        let expected = [
            ("files_read", &a),
            ("files_read", &b),
            ("functions_of_ours", &none),
            (GATHER, &none),
            (GATHER, &none),
        ];
        assert_eq!(read, expected);
        assert_eq!(calls_of(&json!("no gather")).count(), 0);
    }
}
