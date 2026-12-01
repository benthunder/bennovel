use crate::ai_kit::FlowCtx;
use serde_json::json;

/// Where the learning tools write: a book, the wiki's language and the chapter read.
#[derive(Debug, Clone)]
pub struct LearnAt {
    pub novel_id: i64,
    pub lang: String,
    pub chapter: Option<i64>,
}

impl LearnAt {
    /// Counts a change the tools made in the flow's `changes` var.
    pub fn changed(ctx: &mut FlowCtx) {
        let n = ctx.get("changes").and_then(|v| v.as_u64()).unwrap_or(0);
        ctx.set("changes", json!(n + 1));
    }

    /// Marks that the model called a tool in the flow.
    pub fn called(ctx: &mut FlowCtx) {
        ctx.set("called", json!(true));
    }

    /// Whether the model called any tool in the flow.
    pub fn was_called(ctx: &FlowCtx) -> bool {
        ctx.get("called").and_then(|v| v.as_bool()).unwrap_or(false)
    }

    /// The changes the tools made in a flow.
    pub fn changes(ctx: &FlowCtx) -> usize {
        ctx.get("changes").and_then(|v| v.as_u64()).unwrap_or(0) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_changes_in_the_flow() {
        let mut ctx = FlowCtx::new();
        assert_eq!(LearnAt::changes(&ctx), 0);
        LearnAt::changed(&mut ctx);
        LearnAt::changed(&mut ctx);
        assert_eq!(LearnAt::changes(&ctx), 2);
        assert!(!LearnAt::was_called(&ctx));
        LearnAt::called(&mut ctx);
        assert!(LearnAt::was_called(&ctx));
    }
}
