use crate::ai_kit::{Agent, FlowCtx, Step, StepOutcome};
use crate::shared::AppError;

/// Runs an agent and keeps its reply in the var named after the step.
pub struct AgentStep {
    name: &'static str,
    agent: Agent,
}

impl AgentStep {
    pub fn new(name: &'static str, agent: Agent) -> Self {
        Self { name, agent }
    }
}

impl Step for AgentStep {
    fn name(&self) -> &'static str {
        self.name
    }

    fn run(&self, ctx: &mut FlowCtx) -> Result<StepOutcome, AppError> {
        let reply = self.agent.run(ctx)?;
        ctx.set(self.name, reply);
        Ok(StepOutcome::Next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_kit::testing::FakeChat;
    use crate::ai_kit::Prompt;
    use serde_json::json;
    use std::sync::Arc;

    fn step(llm: FakeChat) -> AgentStep {
        AgentStep::new(
            "summary",
            Agent {
                prompt: Prompt::new("summary", "Summarize.", "{{text}}"),
                tools: vec![],
                llm: Arc::new(llm),
                max_turns: 1,
            },
        )
    }

    #[test]
    fn keeps_the_reply_under_the_step_name() {
        let mut ctx = FlowCtx::new().with("text", "long text");
        let outcome = step(FakeChat::new(vec![json!("short")])).run(&mut ctx);
        assert_eq!(outcome.unwrap(), StepOutcome::Next);
        assert_eq!(ctx.str("summary").unwrap(), "short");
    }

    #[test]
    fn an_llm_error_fails_the_step() {
        let mut ctx = FlowCtx::new().with("text", "x");
        assert!(step(FakeChat::new(vec![])).run(&mut ctx).is_err());
    }
}
