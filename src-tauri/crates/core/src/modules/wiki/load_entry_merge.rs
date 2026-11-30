use super::{found_names, merge_sets, ChapterFactsRepo, EntryMerge, WikiRepo, WIKI_LANG};
use crate::shared::AppError;

/// Smart merge for one entry: the original names translated as its name, and the
/// entries that look like it.
pub(crate) async fn load_entry_merge<R: WikiRepo, F: ChapterFactsRepo>(
    repo: &R,
    facts: &F,
    novel_id: i64,
    uid: &str,
) -> Result<EntryMerge, AppError> {
    let all = repo.entries(novel_id).await?;
    let skips = repo.skips(novel_id).await?;
    let found = found_names(&facts.facts_in(novel_id, WIKI_LANG).await?);
    Ok(merge_sets::for_entry(&all, &skips, &found, uid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{wiki_entry, FakeChapterFactsRepo, FakeWikiRepo};

    #[tokio::test]
    async fn finds_the_entries_written_alike() {
        let repo = FakeWikiRepo::default()
            .with(wiki_entry("a", "character", "Seol-Hwi", "Tuyết Huy"))
            .with(wiki_entry("b", "character", "Seol Hwi", "Tuyết Huy"));
        let m = load_entry_merge(&repo, &FakeChapterFactsRepo::default(), 1, "a")
            .await
            .unwrap();
        assert_eq!(m.pairs.len(), 1);
    }
}
