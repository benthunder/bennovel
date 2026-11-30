use super::{BoxFuture, FlowCtx};
use crate::shared::AppError;
use serde_json::Value;

/// A function the model can call.
pub trait Tool: Send + Sync {
    /// snake_case, English; the name the model calls.
    fn name(&self) -> &'static str;
    /// OpenAI function schema without the name: `{ "description", "parameters" }`.
    fn schema(&self) -> Value;
    fn run<'a>(
        &'a self,
        args: Value,
        ctx: &'a mut FlowCtx,
    ) -> BoxFuture<'a, Result<Value, AppError>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeTool;
    use serde_json::json;

    #[tokio::test]
    async fn a_tool_is_usable_as_a_trait_object() {
        let tool: Box<dyn Tool> = Box::new(FakeTool::new("lookup_term", json!({ "ok": true })));
        let mut ctx = FlowCtx::new();
        assert_eq!(tool.name(), "lookup_term");
        assert_eq!(
            tool.run(json!({}), &mut ctx).await.unwrap(),
            json!({ "ok": true })
        );
    }
}
