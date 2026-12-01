use super::{found_names, ChapterFactsRepo, MergeRecords, WikiReader, WIKI_LANG};
use crate::shared::AppError;

/// What the book knows about its live entries, for the smart merge AI.
pub(crate) async fn load_records<R: WikiReader, F: ChapterFactsRepo>(
    repo: &R,
    facts: &F,
    novel_id: i64,
) -> Result<MergeRecords, AppError> {
    let found = found_names(&facts.facts_in(novel_id, WIKI_LANG).await?);
    Ok(MergeRecords::new(
        repo.entries(novel_id).await?,
        &found,
        &repo.relations(novel_id).await?,
        &repo.book_lang(novel_id).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeChapterFactsRepo, FakeWikiRepo};

    #[tokio::test]
    async fn reads_entries_spellings_and_the_book_language() {
        let repo = FakeWikiRepo::default().with_entry("Lin", None);
        let facts = FakeChapterFactsRepo::default().with_facts(
            2,
            "vi",
            &[r#"{"entries":[{"name":"Lin","translated":"Lâm"}]}"#],
        );
        let rec = load_records(&repo, &facts, 1).await.unwrap();
        assert_eq!(rec.book, "Vietnamese");
        let lin = rec.get("Lin").unwrap();
        assert_eq!(rec.spellings(lin), vec![("Lâm".to_string(), vec![2])]);
    }
}
