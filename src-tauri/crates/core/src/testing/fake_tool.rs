use crate::ai_kit::{BoxFuture, FlowCtx, Tool};
use crate::shared::AppError;
use serde_json::{json, Value};
use std::sync::Mutex;

/// A tool that always answers `result` and records the args it was called with.
pub struct FakeTool {
    name: &'static str,
    result: Value,
    calls: Mutex<Vec<Value>>,
}

impl FakeTool {
    pub fn new(name: &'static str, result: Value) -> Self {
        Self {
            name,
            result,
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn calls(&self) -> Vec<Value> {
        self.calls.lock().unwrap().clone()
    }
}

impl Tool for FakeTool {
    fn name(&self) -> &'static str {
        self.name
    }

    fn schema(&self) -> Value {
        json!({ "description": "fake", "parameters": { "type": "object", "properties": {} } })
    }

    fn run<'a>(
        &'a self,
        args: Value,
        _ctx: &'a mut FlowCtx,
    ) -> BoxFuture<'a, Result<Value, AppError>> {
        self.calls.lock().unwrap().push(args);
        Box::pin(std::future::ready(Ok(self.result.clone())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answers_its_result_and_records_args() {
        let tool = FakeTool::new("t", json!(1));
        assert_eq!(
            tool.run(json!({ "a": 1 }), &mut FlowCtx::new())
                .await
                .unwrap(),
            json!(1)
        );
        assert_eq!(tool.calls(), vec![json!({ "a": 1 })]);
    }
}
