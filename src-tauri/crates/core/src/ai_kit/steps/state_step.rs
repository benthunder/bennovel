use crate::ai_kit::{BoxFuture, FlowCtx, Step, StepOutcome};
use crate::shared::AppError;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::future::Future;

type StateFn<S> = dyn Fn(S) -> BoxFuture<'static, Result<(S, StepOutcome), AppError>> + Send + Sync;

/// A step on a typed state kept as JSON in one var: it reads the state, works on it
/// and writes it back, so steps still share only `FlowCtx.vars`.
pub struct StateStep<S> {
    name: &'static str,
    key: &'static str,
    f: Box<StateFn<S>>,
}

impl<S: Serialize + DeserializeOwned + Send + 'static> StateStep<S> {
    /// A step whose work is sync.
    pub fn new(
        name: &'static str,
        key: &'static str,
        f: impl Fn(S) -> Result<(S, StepOutcome), AppError> + Send + Sync + 'static,
    ) -> Self {
        Self::new_async(name, key, move |s| std::future::ready(f(s)))
    }

    /// A step whose work awaits (ports, other flows).
    pub fn new_async<Fut>(
        name: &'static str,
        key: &'static str,
        f: impl Fn(S) -> Fut + Send + Sync + 'static,
    ) -> Self
    where
        Fut: Future<Output = Result<(S, StepOutcome), AppError>> + Send + 'static,
    {
        Self {
            name,
            key,
            f: Box::new(move |s| Box::pin(f(s))),
        }
    }

    async fn work(&self, ctx: &mut FlowCtx) -> Result<StepOutcome, AppError> {
        let value = ctx
            .get(self.key)
            .cloned()
            .ok_or_else(|| AppError::Invalid(format!("state `{}` is missing", self.key)))?;
        let state = serde_json::from_value(value).map_err(|e| AppError::Other(e.to_string()))?;
        let (state, next) = (self.f)(state).await?;
        let value = serde_json::to_value(state).map_err(|e| AppError::Other(e.to_string()))?;
        ctx.set(self.key, value);
        Ok(next)
    }
}

impl<S: Serialize + DeserializeOwned + Send + 'static> Step for StateStep<S> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn run<'a>(&'a self, ctx: &'a mut FlowCtx) -> BoxFuture<'a, Result<StepOutcome, AppError>> {
        Box::pin(self.work(ctx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::Flow;
    use serde::Deserialize;

    #[derive(Serialize, Deserialize)]
    struct Count {
        n: u32,
    }

    fn add(name: &'static str, by: u32) -> Box<dyn Step> {
        Box::new(StateStep::new(name, "count", move |c: Count| {
            let next = match name {
                "ten" => StepOutcome::Goto("last"),
                _ => StepOutcome::Next,
            };
            Ok((Count { n: c.n + by }, next))
        }))
    }

    #[tokio::test]
    async fn steps_work_on_the_state_and_branch() {
        let flow = Flow {
            name: "count",
            steps: vec![
                add("one", 1),
                add("ten", 10),
                add("skipped", 100),
                add("last", 1000),
            ],
        };
        let mut ctx = FlowCtx::new().with("count", serde_json::json!({ "n": 0 }));
        flow.run(&mut ctx).await.unwrap();
        assert_eq!(ctx.get("count").unwrap()["n"], 1011);
        assert_eq!(ctx.trace.len(), 3);
    }

    #[tokio::test]
    async fn an_async_step_awaits_its_work() {
        let step = StateStep::new_async("later", "count", |c: Count| async move {
            Ok((Count { n: c.n + 1 }, StepOutcome::Done))
        });
        let mut ctx = FlowCtx::new().with("count", serde_json::json!({ "n": 1 }));
        step.run(&mut ctx).await.unwrap();
        assert_eq!(ctx.get("count").unwrap()["n"], 2);
    }

    #[tokio::test]
    async fn a_missing_state_is_an_error() {
        let mut ctx = FlowCtx::new();
        let err = add("one", 1).run(&mut ctx).await.unwrap_err();
        assert_eq!(err.to_string(), "state `count` is missing");
    }
}
