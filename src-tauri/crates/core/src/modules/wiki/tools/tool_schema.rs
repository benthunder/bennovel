use crate::modules::wiki::flows::learn_prompts::learn_tools;
use serde_json::{json, Value};

/// The schema (description and parameters) of learning tool `name` in `lang`.
pub(crate) fn tool_schema(lang: &str, name: &str) -> Value {
    learn_tools(lang)
        .as_array()
        .and_then(|tools| tools.iter().find(|t| t["function"]["name"] == name))
        .map(|t| {
            let f = &t["function"];
            json!({ "description": f["description"], "parameters": f["parameters"] })
        })
        .unwrap_or_else(|| json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_tool_without_its_name() {
        let s = tool_schema("vi", "wiki_upsert");
        assert!(s["parameters"]["properties"]["noun"].is_object() && s.get("name").is_none());
        assert_eq!(tool_schema("en", "nope"), json!({}));
    }
}
