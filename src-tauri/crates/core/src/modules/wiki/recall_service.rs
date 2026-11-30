use super::{WikiRecall, WikiRepo};
use crate::shared::AppError;

/// What a book's wiki tells a translation of the names in its text.
pub struct WikiRecallService<R: WikiRepo> {
    repo: R,
}

impl<R: WikiRepo> WikiRecallService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// What the wiki knows of the proper nouns `text` names (`WikiRecall`).
    pub async fn recall(
        &self,
        novel_id: i64,
        text: &str,
        lang: &str,
    ) -> Result<WikiRecall, AppError> {
        let entries = self.repo.entries(novel_id).await?;
        let relations = self.repo.relations(novel_id).await?;
        Ok(WikiRecall::find(&entries, &relations, text, lang))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::WikiEntry;
    use crate::testing::FakeWikiRepo;

    #[tokio::test]
    async fn recalls_the_book_s_live_entries() {
        let repo = FakeWikiRepo::default()
            .with(WikiEntry {
                uid: "a".into(),
                kind: "character".into(),
                name: "林动".into(),
                names: [("vi".to_string(), "Lâm Động".to_string())].into(),
                ..Default::default()
            })
            .with_entry("林琅天", None)
            .with_relation("r", "林琅天", "a", None);
        let s = WikiRecallService::new(repo);
        let text = "林动 看着 林琅天。";
        let p = s.recall(1, text, "vi").await.unwrap().prompt(text);
        assert!(p.contains("- 林动 → Lâm Động (nhân vật)"), "{p}");
        assert!(p.contains("Quan hệ:\n- 林琅天"), "{p}");
    }
}
