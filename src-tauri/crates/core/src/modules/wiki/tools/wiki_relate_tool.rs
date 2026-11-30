use super::tool_schema::tool_schema;
use super::LearnAt;
use crate::ai_kit::{BoxFuture, FlowCtx, Tool};
use crate::modules::wiki::{AiRelation, ChapterFactsRepo, WikiLearnService, WikiRepo};
use crate::shared::AppError;
use serde_json::{json, Value};
use std::sync::Arc;

/// `wiki_relate`: records a relation between two entries, by original names.
pub struct WikiRelateTool<R: WikiRepo, F: ChapterFactsRepo> {
    service: Arc<WikiLearnService<R, F>>,
    at: LearnAt,
}

impl<R: WikiRepo, F: ChapterFactsRepo> WikiRelateTool<R, F> {
    pub fn new(service: Arc<WikiLearnService<R, F>>, at: LearnAt) -> Self {
        Self { service, at }
    }
}

impl<R: WikiRepo, F: ChapterFactsRepo> Tool for WikiRelateTool<R, F> {
    fn name(&self) -> &'static str {
        "wiki_relate"
    }

    fn schema(&self) -> Value {
        tool_schema(&self.at.lang, self.name())
    }

    fn run<'a>(
        &'a self,
        args: Value,
        ctx: &'a mut FlowCtx,
    ) -> BoxFuture<'a, Result<Value, AppError>> {
        Box::pin(async move {
            LearnAt::called(ctx);
            let item = match serde_json::from_value::<AiRelation>(args) {
                Ok(item) => item,
                Err(e) => return Ok(json!({ "ok": false, "error": e.to_string() })),
            };
            let at = &self.at;
            match self
                .service
                .relate(at.novel_id, &at.lang, at.chapter, &item)
                .await?
            {
                Ok(_) => {
                    LearnAt::changed(ctx);
                    Ok(json!({ "ok": true }))
                }
                Err(why) => Ok(json!({ "ok": false, "error": why })),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeChapterFactsRepo, FakeWikiRepo};

    #[tokio::test]
    async fn a_relation_needs_both_entries_first() {
        let service = Arc::new(WikiLearnService::new(
            FakeWikiRepo::default(),
            FakeChapterFactsRepo::default(),
        ));
        let at = LearnAt {
            novel_id: 1,
            lang: "vi".into(),
            chapter: None,
        };
        let tool = WikiRelateTool::new(service, at);
        let mut ctx = FlowCtx::new();
        let args = json!({ "from": "A", "to": "B", "relation": "friend_of" });
        let answer = tool.run(args, &mut ctx).await.unwrap();
        assert_eq!(answer["error"], "add both entries with wiki_upsert first");
        assert_eq!(LearnAt::changes(&ctx), 0);
    }
}
