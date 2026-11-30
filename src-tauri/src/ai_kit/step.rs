use super::{FlowCtx, StepOutcome};
use crate::shared::AppError;

/// One unit of a flow; reads and writes only `FlowCtx.vars`.
pub trait Step: Send + Sync {
    fn name(&self) -> &'static str;
    fn run(&self, ctx: &mut FlowCtx) -> Result<StepOutcome, AppError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::steps::FnStep;

    #[test]
    fn a_step_is_usable_as_a_trait_object() {
        let step: Box<dyn Step> = Box::new(FnStep::new("mark", |ctx| {
            ctx.set("marked", true);
            Ok(StepOutcome::Next)
        }));
        let mut ctx = FlowCtx::new();
        assert_eq!(step.run(&mut ctx).unwrap(), StepOutcome::Next);
        assert_eq!(ctx.get("marked"), Some(&true.into()));
    }
}
