/// What a flow does after a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepOutcome {
    Next,
    Goto(&'static str),
    Done,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goto_compares_by_step_name() {
        assert_eq!(StepOutcome::Goto("a"), StepOutcome::Goto("a"));
        assert_ne!(StepOutcome::Goto("a"), StepOutcome::Next);
    }
}
