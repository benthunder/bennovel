use super::*;

use super::union_sets::UnionSets;

/// Two names closer than this (cosine distance) are the same original, written another
/// way (case, marks, hyphens).
const SAME: f32 = 0.06;

impl<R, F, N, T> WikiMergeService<R, F, N, T>
where
    R: WikiRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    /// Merges the book's entries whose names in `lang` land together in the names table
    /// (closer than `SAME`: the same original, folded), many into one: linked entries
    /// make one set kept as a single entry (the user's, else the one met first). Two
    /// entries of the user's are never merged, nor a pair set aside. Needs the names
    /// given their vectors (`NameIndex::reindex`); returns the merges made.
    pub async fn merge_near(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        let pairs = self.names.close_pairs(novel_id, lang, SAME).await?;
        if pairs.is_empty() {
            return Ok(0);
        }
        let skips = self.repo.skips(novel_id).await?;
        let live: HashMap<String, WikiEntry> = self
            .repo
            .entries(novel_id)
            .await?
            .into_iter()
            .map(|e| (e.uid.clone(), e))
            .collect();
        let mut sets = UnionSets::default();
        for (a, b, _) in &pairs {
            let (Some(ea), Some(eb)) = (live.get(a), live.get(b)) else {
                continue;
            };
            let user = ea.source == "user" && eb.source == "user";
            if a == b || user || skips.contains(&skip_key([a.as_str(), b.as_str()])) {
                continue;
            }
            sets.link(a, b);
        }
        let mut merges = 0;
        for set in sets.all() {
            let mut set: Vec<&WikiEntry> = set.iter().filter_map(|u| live.get(u)).collect();
            set.sort_by_key(|e| {
                (
                    e.source != "user",
                    e.first_chapter.unwrap_or(i64::MAX),
                    e.uid.clone(),
                )
            });
            let into = set[0];
            for from in &set[1..] {
                if from.source == "user" && into.source == "user" {
                    continue;
                }
                if self.merge(&from.uid, &into.uid, false).await.is_ok() {
                    merges += 1;
                }
            }
        }
        Ok(merges)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::*;
    use super::*;

    #[tokio::test]
    async fn names_written_two_ways_merge_into_the_one_met_first() {
        let names = FakeNameIndex::default()
            .with_pair("a", "b", 0.01)
            .with_pair("b", "c", 0.2);
        let s = WikiMergeService::new(
            pair(),
            FakeChapterFactsRepo::default(),
            names,
            FakeTranslationRewriter::default(),
        );
        assert_eq!(s.merge_near(1, "vi").await.unwrap(), 1);
        let left: Vec<String> = s
            .repo
            .entries(1)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.uid)
            .collect();
        assert_eq!(left, vec!["a", "c"]);
    }

    #[tokio::test]
    async fn a_pair_set_aside_or_two_of_the_user_s_stay_apart() {
        let mut user = entry("b", "Seol Hwi", "Tuyết Huy", Some(5));
        user.source = "user".into();
        let mut mine = entry("a", "Seol-Hwi", "Tuyết Hui", Some(2));
        mine.source = "user".into();
        let names = || FakeNameIndex::default().with_pair("a", "b", 0.01);
        let s = WikiMergeService::new(
            FakeWikiRepo::default().with(mine).with(user),
            FakeChapterFactsRepo::default(),
            names(),
            FakeTranslationRewriter::default(),
        );
        assert_eq!(s.merge_near(1, "vi").await.unwrap(), 0);
        let s = WikiMergeService::new(
            pair(),
            FakeChapterFactsRepo::default(),
            names(),
            FakeTranslationRewriter::default(),
        );
        s.repo.add_skip(1, &skip_key(["a", "b"]), 1).await.unwrap();
        assert_eq!(s.merge_near(1, "vi").await.unwrap(), 0);
    }
}
