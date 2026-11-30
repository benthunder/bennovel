use serde::Serialize;
use serde_json::Value;

/// One step run: the vars it saw, the vars it changed (or its error) and its time.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepTrace {
    pub step: &'static str,
    pub input: Value,
    pub output: Value,
    pub ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_for_debug_dumps() {
        let trace = StepTrace {
            step: "load",
            input: json!({}),
            output: json!({ "a": 1 }),
            ms: 3,
        };
        let dumped = serde_json::to_value(&trace).unwrap();
        assert_eq!(dumped["step"], "load");
        assert_eq!(dumped["output"]["a"], 1);
    }
}
