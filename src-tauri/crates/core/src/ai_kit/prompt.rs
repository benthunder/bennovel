use crate::shared::AppError;
use serde_json::{Map, Value};

/// System and user templates; `{{var}}` is filled from `FlowCtx.vars`.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub name: &'static str,
    pub system: String,
    pub user: String,
}

impl Prompt {
    pub fn new(name: &'static str, system: impl Into<String>, user: impl Into<String>) -> Self {
        Self {
            name,
            system: system.into(),
            user: user.into(),
        }
    }

    /// (system, user) with every `{{var}}` filled; a missing var is an error.
    pub fn render(&self, vars: &Map<String, Value>) -> Result<(String, String), AppError> {
        Ok((fill(&self.system, vars)?, fill(&self.user, vars)?))
    }
}

fn fill(template: &str, vars: &Map<String, Value>) -> Result<String, AppError> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after
            .find("}}")
            .ok_or_else(|| AppError::Invalid("unclosed `{{` in prompt".into()))?;
        let key = after[..end].trim();
        match vars.get(key) {
            Some(Value::String(s)) => out.push_str(s),
            Some(other) => out.push_str(&other.to_string()),
            None => return Err(AppError::Invalid(format!("prompt var `{key}` is missing"))),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::FlowCtx;

    #[test]
    fn fills_strings_raw_and_other_values_as_json() {
        let ctx = FlowCtx::new().with("lang", "vi").with("n", 2);
        let prompt = Prompt::new("t", "Translate to {{ lang }}.", "{{n}} parts");
        assert_eq!(
            prompt.render(&ctx.vars).unwrap(),
            ("Translate to vi.".into(), "2 parts".into())
        );
    }

    #[test]
    fn missing_var_is_an_error() {
        let prompt = Prompt::new("t", "{{nope}}", "");
        assert!(prompt.render(&FlowCtx::new().vars).is_err());
    }

    #[test]
    fn unclosed_braces_are_an_error() {
        let prompt = Prompt::new("t", "a {{b", "");
        assert!(prompt.render(&FlowCtx::new().vars).is_err());
    }
}
