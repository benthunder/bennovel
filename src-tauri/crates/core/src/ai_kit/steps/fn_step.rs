use crate::ai_kit::{FlowCtx, Step, StepOutcome};
use crate::shared::AppError;

type StepFn = dyn Fn(&mut FlowCtx) -> Result<StepOutcome, AppError> + Send + Sync;

/// A plain function as a step (load, save, check...).
pub struct FnStep {
    name: &'static str,
    f: Box<StepFn>,
}

impl FnStep {
    pub fn new(
        name: &'static str,
        f: impl Fn(&mut FlowCtx) -> Result<StepOutcome, AppError> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name,
            f: Box::new(f),
        }
    }
}

impl Step for FnStep {
    fn name(&self) -> &'static str {
        self.name
    }

    fn run(&self, ctx: &mut FlowCtx) -> Result<StepOutcome, AppError> {
        (self.f)(ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_the_function_with_the_ctx() {
        let step = FnStep::new("double", |ctx| {
            let n = ctx.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
            ctx.set("n", n * 2);
            Ok(StepOutcome::Done)
        });
        let mut ctx = FlowCtx::new().with("n", 4);
        assert_eq!(step.name(), "double");
        assert_eq!(step.run(&mut ctx).unwrap(), StepOutcome::Done);
        assert_eq!(ctx.get("n"), Some(&8.into()));
    }
}
