use super::{FlowCtx, Step, StepOutcome, StepTrace};
use crate::shared::AppError;
use serde_json::{json, Map, Value};
use std::time::Instant;

/// Guards against a `Goto` loop that never ends.
const MAX_HOPS: usize = 1000;

/// Steps run in order (or by `Goto`), each traced into `FlowCtx.trace`.
pub struct Flow {
    pub name: &'static str,
    pub steps: Vec<Box<dyn Step>>,
}

impl Flow {
    pub async fn run(&self, ctx: &mut FlowCtx) -> Result<(), AppError> {
        let mut at = 0;
        for _ in 0..MAX_HOPS {
            let Some(step) = self.steps.get(at) else {
                return Ok(());
            };
            let before = ctx.vars.clone();
            let start = Instant::now();
            let result = step.run(ctx).await;
            let output = match &result {
                Ok(_) => changed(&before, &ctx.vars),
                Err(e) => json!({ "error": e.to_string() }),
            };
            ctx.trace.push(StepTrace {
                step: step.name(),
                input: Value::Object(before),
                output,
                ms: start.elapsed().as_millis() as u64,
            });
            at = match result? {
                StepOutcome::Next => at + 1,
                StepOutcome::Done => return Ok(()),
                StepOutcome::Goto(name) => self.index_of(name)?,
            };
        }
        Err(AppError::Invalid(format!(
            "flow `{}` ran more than {MAX_HOPS} steps",
            self.name
        )))
    }

    fn index_of(&self, name: &str) -> Result<usize, AppError> {
        self.steps
            .iter()
            .position(|s| s.name() == name)
            .ok_or_else(|| AppError::Invalid(format!("flow `{}` has no step `{name}`", self.name)))
    }
}

/// The vars a step added or changed.
fn changed(before: &Map<String, Value>, after: &Map<String, Value>) -> Value {
    after
        .iter()
        .filter(|(k, v)| before.get(*k) != Some(*v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<Map<_, _>>()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::steps::{AgentStep, FnStep};
    use crate::ai_kit::{Agent, Prompt};
    use crate::testing::{FakeChat, FakeTool};
    use std::sync::Arc;

    fn counter(name: &'static str) -> Box<dyn Step> {
        Box::new(FnStep::new(name, |ctx| {
            let n = ctx.get("n").and_then(Value::as_i64).unwrap_or(0);
            ctx.set("n", n + 1);
            Ok(StepOutcome::Next)
        }))
    }

    #[tokio::test]
    async fn runs_steps_in_order_and_traces_each() {
        let flow = Flow {
            name: "count",
            steps: vec![counter("a"), counter("b")],
        };
        let mut ctx = FlowCtx::new();
        flow.run(&mut ctx).await.unwrap();
        assert_eq!(ctx.get("n"), Some(&json!(2)));
        let steps: Vec<_> = ctx.trace.iter().map(|t| t.step).collect();
        assert_eq!(steps, vec!["a", "b"]);
        assert_eq!(ctx.trace[1].input, json!({ "n": 1 }));
        assert_eq!(ctx.trace[1].output, json!({ "n": 2 }));
    }

    #[tokio::test]
    async fn goto_jumps_and_done_stops() {
        let flow = Flow {
            name: "loop",
            steps: vec![
                counter("inc"),
                Box::new(FnStep::new("check", |ctx| {
                    Ok(match ctx.get("n").and_then(Value::as_i64) {
                        Some(n) if n < 3 => StepOutcome::Goto("inc"),
                        _ => StepOutcome::Done,
                    })
                })),
                counter("never"),
            ],
        };
        let mut ctx = FlowCtx::new();
        flow.run(&mut ctx).await.unwrap();
        assert_eq!(ctx.get("n"), Some(&json!(3)));
        assert!(ctx.trace.iter().all(|t| t.step != "never"));
    }

    #[tokio::test]
    async fn a_failing_step_is_traced_with_its_error() {
        let flow = Flow {
            name: "fail",
            steps: vec![Box::new(FnStep::new("boom", |_| {
                Err(AppError::Invalid("bad".into()))
            }))],
        };
        let mut ctx = FlowCtx::new();
        assert!(flow.run(&mut ctx).await.is_err());
        assert_eq!(ctx.trace[0].output, json!({ "error": "bad" }));
    }

    #[tokio::test]
    async fn goto_to_an_unknown_step_is_an_error() {
        let flow = Flow {
            name: "lost",
            steps: vec![Box::new(FnStep::new("go", |_| {
                Ok(StepOutcome::Goto("nowhere"))
            }))],
        };
        assert!(flow.run(&mut FlowCtx::new()).await.is_err());
    }

    #[tokio::test]
    async fn an_endless_loop_is_stopped() {
        let flow = Flow {
            name: "forever",
            steps: vec![Box::new(FnStep::new("again", |_| {
                Ok(StepOutcome::Goto("again"))
            }))],
        };
        assert!(flow.run(&mut FlowCtx::new()).await.is_err());
    }

    #[tokio::test]
    async fn runs_an_agent_flow_end_to_end() {
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_call("lookup_term", json!({ "term": "Lin" })),
            json!("Lâm đi."),
        ]));
        let flow = Flow {
            name: "translate_line",
            steps: vec![
                Box::new(FnStep::new("load", |ctx| {
                    ctx.set("text", "Lin goes.");
                    Ok(StepOutcome::Next)
                })),
                Box::new(AgentStep::new(
                    "translate",
                    Agent {
                        prompt: Prompt::new("translate", "To {{lang}}.", "{{text}}"),
                        tools: vec![Arc::new(FakeTool::new("lookup_term", json!("Lâm")))],
                        llm,
                        max_turns: 3,
                    },
                )),
            ],
        };
        let mut ctx = FlowCtx::new().with("lang", "vi");
        flow.run(&mut ctx).await.unwrap();
        assert_eq!(ctx.str("translate").unwrap(), "Lâm đi.");
        assert_eq!(ctx.trace.len(), 2);
    }
}
