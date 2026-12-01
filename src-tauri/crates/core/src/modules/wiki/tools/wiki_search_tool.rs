use super::tool_schema::tool_schema;
use super::LearnAt;
use crate::ai_kit::{BoxFuture, FlowCtx, Tool};
use crate::modules::wiki::search_entries::search_entries;
use crate::modules::wiki::{ChapterFactsRepo, WikiLearnService, WikiRepo};
use crate::shared::AppError;
use serde_json::{json, Value};
use std::sync::Arc;

/// Entries found per search.
const FOUND: usize = 8;

/// `wiki_search`: what the book's wiki knows under a name, alias or description.
pub struct WikiSearchTool<R: WikiRepo, F: ChapterFactsRepo> {
    service: Arc<WikiLearnService<R, F>>,
    at: LearnAt,
}

impl<R: WikiRepo, F: ChapterFactsRepo> WikiSearchTool<R, F> {
    pub fn new(service: Arc<WikiLearnService<R, F>>, at: LearnAt) -> Self {
        Self { service, at }
    }
}

impl<R: WikiRepo, F: ChapterFactsRepo> Tool for WikiSearchTool<R, F> {
    fn name(&self) -> &'static str {
        "wiki_search"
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
            let q = args["query"].as_str().unwrap_or_default();
            LearnAt::called(ctx);
            let all = self.service.entries(self.at.novel_id).await?;
            let lang = self.at.lang.as_str();
            let found: Vec<Value> = search_entries(all, q, FOUND)
                .iter()
                .map(|e| {
                    json!({
                        "name": e.name, "kind": e.kind, "translated": e.names.get(lang),
                        "aliases": e.aliases, "summary": e.summary_in(lang), "rank": e.rank,
                    })
                })
                .collect();
            Ok(json!(found))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{wiki_entry, FakeChapterFactsRepo, FakeWikiRepo};

    #[tokio::test]
    async fn answers_the_entries_found_in_the_language() {
        let repo = FakeWikiRepo::default().with(wiki_entry("a", "character", "Lin", "Lâm"));
        let repo = Arc::new(WikiLearnService::new(repo, FakeChapterFactsRepo::default()));
        let at = LearnAt {
            novel_id: 1,
            lang: "vi".into(),
            chapter: None,
        };
        let tool = WikiSearchTool::new(repo, at);
        let found = tool
            .run(json!({ "query": "lin" }), &mut FlowCtx::new())
            .await
            .unwrap();
        assert_eq!(found[0]["translated"], "Lâm");
        assert!(tool.schema()["parameters"]["properties"]["query"].is_object());
    }
}
