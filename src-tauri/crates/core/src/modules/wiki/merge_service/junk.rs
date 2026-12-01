use super::*;
use crate::modules::wiki::junk_entries::junk_entries;
use crate::modules::wiki::JunkEntry;

impl<R, F, N, T> WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    /// The entries to offer for removal in smart merge (`junk_entries`).
    pub async fn junk(&self, novel_id: i64) -> Result<Vec<JunkEntry>, AppError> {
        Ok(junk_entries(&self.records(novel_id).await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::JunkReason;
    use crate::testing::{
        wiki_entry, FakeChapterFactsRepo, FakeNameIndex, FakeTranslationRewriter, FakeWikiRepo,
    };

    #[tokio::test]
    async fn a_title_in_the_wiki_is_offered_for_removal() {
        let s = WikiMergeService::new(
            FakeWikiRepo::default()
                .with(wiki_entry("a", "character", "Saint", "thánh nhân"))
                .with(wiki_entry("b", "character", "Lin Dong", "Lâm Động")),
            FakeChapterFactsRepo::default(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let junk = s.junk(1).await.unwrap();
        assert_eq!(junk.len(), 1);
        assert_eq!(
            (junk[0].entry.uid.as_str(), junk[0].reason),
            ("a", JunkReason::CommonNoun)
        );
    }
}
