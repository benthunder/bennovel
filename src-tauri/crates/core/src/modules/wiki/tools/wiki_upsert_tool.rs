use super::tool_schema::tool_schema;
use super::LearnAt;
use crate::ai_kit::{BoxFuture, FlowCtx, Tool};
use crate::modules::wiki::{AiEntry, ChapterFactsRepo, WikiLearnService, WikiRepo};
use crate::shared::AppError;
use serde_json::{json, Value};
use std::sync::Arc;

/// `wiki_upsert`: adds an entry, or new facts to a known one.
pub struct WikiUpsertTool<R: WikiRepo, F: ChapterFactsRepo> {
    service: Arc<WikiLearnService<R, F>>,
    at: LearnAt,
}

impl<R: WikiRepo, F: ChapterFactsRepo> WikiUpsertTool<R, F> {
    pub fn new(service: Arc<WikiLearnService<R, F>>, at: LearnAt) -> Self {
        Self { service, at }
    }
}

impl<R: WikiRepo, F: ChapterFactsRepo> Tool for WikiUpsertTool<R, F> {
    fn name(&self) -> &'static str {
        "wiki_upsert"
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
            let item = match serde_json::from_value::<AiEntry>(args) {
                Ok(item) => item,
                Err(e) => return Ok(json!({ "ok": false, "error": e.to_string() })),
            };
            let at = &self.at;
            match self
                .service
                .upsert(at.novel_id, &at.lang, at.chapter, item)
                .await?
            {
                Some(_) => {
                    LearnAt::changed(ctx);
                    Ok(json!({ "ok": true }))
                }
                None => {
                    Ok(json!({ "ok": false, "error": "the user removed this entry; leave it out" }))
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeChapterFactsRepo, FakeWikiRepo};

    #[tokio::test]
    async fn adds_an_entry_and_counts_it() {
        let service = Arc::new(WikiLearnService::new(
            FakeWikiRepo::default(),
            FakeChapterFactsRepo::default(),
        ));
        let at = LearnAt {
            novel_id: 1,
            lang: "vi".into(),
            chapter: Some(2),
        };
        let tool = WikiUpsertTool::new(service, at);
        let mut ctx = FlowCtx::new();
        let args = json!({ "name": "林动", "noun": "proper", "kind": "character", "translated": "Lâm Động" });
        assert_eq!(
            tool.run(args, &mut ctx).await.unwrap(),
            json!({ "ok": true })
        );
        assert_eq!(LearnAt::changes(&ctx), 1);
        let bad = tool.run(json!({ "name": 3 }), &mut ctx).await.unwrap();
        assert_eq!(bad["ok"], false);
    }
}
