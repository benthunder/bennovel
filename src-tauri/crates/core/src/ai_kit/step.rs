use super::{BoxFuture, FlowCtx, StepOutcome};
use crate::shared::AppError;

/// One unit of a flow; reads and writes only `FlowCtx.vars`.
pub trait Step: Send + Sync {
    fn name(&self) -> &'static str;
    fn run<'a>(&'a self, ctx: &'a mut FlowCtx) -> BoxFuture<'a, Result<StepOutcome, AppError>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::steps::FnStep;

    #[tokio::test]
    async fn a_step_is_usable_as_a_trait_object() {
        let step: Box<dyn Step> = Box::new(FnStep::new("mark", |ctx| {
            ctx.set("marked", true);
            Ok(StepOutcome::Next)
        }));
        let mut ctx = FlowCtx::new();
        assert_eq!(step.run(&mut ctx).await.unwrap(), StepOutcome::Next);
        assert_eq!(ctx.get("marked"), Some(&true.into()));
    }
}
