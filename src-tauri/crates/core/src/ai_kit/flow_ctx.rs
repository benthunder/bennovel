use super::StepTrace;
use crate::shared::AppError;
use serde_json::{Map, Value};

/// State shared by the steps of one flow run.
#[derive(Debug, Default, Clone)]
pub struct FlowCtx {
    pub vars: Map<String, Value>,
    pub trace: Vec<StepTrace>,
}

impl FlowCtx {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.set(key, value);
        self
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.vars.insert(key.to_string(), value.into());
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.vars.get(key)
    }

    /// A string var; missing or not a string is an error.
    pub fn str(&self, key: &str) -> Result<&str, AppError> {
        self.get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| AppError::Invalid(format!("flow var `{key}` is not a string")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_was_set() {
        let ctx = FlowCtx::new().with("lang", "vi").with("n", 3);
        assert_eq!(ctx.str("lang").unwrap(), "vi");
        assert_eq!(ctx.get("n"), Some(&Value::from(3)));
    }

    #[test]
    fn str_rejects_missing_and_non_string_vars() {
        let ctx = FlowCtx::new().with("n", 3);
        assert!(ctx.str("n").is_err());
        assert!(ctx.str("missing").is_err());
    }
}
