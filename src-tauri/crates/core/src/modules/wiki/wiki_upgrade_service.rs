//! One-time cleanups of what older versions let into the wiki, run once a library file
//! is brought up to the schema step that made them unneeded.

use super::name_rules::kept_aliases;
use super::noun_rules::{
    chapter_heading, common_noun, numbered, proper_aliases, proper_noun, raw_alias, title_kind,
};
use super::relation_kind::{english_rel, rel_type, REL_TYPES, REL_VI_OTHER};
use super::{
    names_in_vi, ChapterFactsRepo, NameIndex, TranslationRewriter, WikiEntry, WikiMergeService,
    WikiRepo, WikiUpgradeRepo, WIKI_LANG,
};
use crate::shared::{now_ms, AppError};
use std::collections::{BTreeSet, HashSet};

/// The schema step after which the wiki only keeps proper nouns (`tidy_all`).
const TIDY_VERSION: usize = 24;
/// The step after which aliases that are a piece of the entry's name are gone.
const PIECES_VERSION: usize = 26;
/// The step after which common nouns among aliases and translated names are gone.
const COMMON_VERSION: usize = 28;

/// The wiki cleanups an upgraded library file needs.
pub struct WikiUpgradeService<R, F, N, T>
where
    R: WikiRepo + WikiUpgradeRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    merge: WikiMergeService<R, F, N, T>,
}

impl<R, F, N, T> WikiUpgradeService<R, F, N, T>
where
    R: WikiRepo + WikiUpgradeRepo,
    F: ChapterFactsRepo,
    N: NameIndex,
    T: TranslationRewriter,
{
    pub fn new(merge: WikiMergeService<R, F, N, T>) -> Self {
        Self { merge }
    }

    fn repo(&self) -> &R {
        self.merge.repo()
    }

    /// Runs the cleanups a file that had `from` schema steps before migrating needs.
    pub async fn after_migration(&self, from: usize) -> Result<(), AppError> {
        if from < TIDY_VERSION {
            self.tidy_all().await?;
        }
        if from < PIECES_VERSION {
            self.drop_pieces_all().await?;
            self.tidy_vi_all().await?;
        }
        if from < COMMON_VERSION {
            self.drop_common_all().await?;
        }
        Ok(())
    }

    /// `tidy` for every book; a book that changed gets its names table rebuilt.
    pub async fn tidy_all(&self) -> Result<(), AppError> {
        for book in self.repo().wiki_books().await? {
            if self.tidy(book).await? > 0 {
                self.reindex(book).await;
            }
        }
        Ok(())
    }

    /// Cleans what older versions let the AI write: chapter headings and titles taken for
    /// names, a Vietnamese name kept as the original of a foreign book, the AI's entries
    /// that are common nouns, and one named as another's alias (merged into it). The
    /// user's own entries keep their names. Returns the changes made.
    pub async fn tidy(&self, novel_id: i64) -> Result<usize, AppError> {
        let repo = self.repo();
        let all = repo.entries(novel_id).await?;
        let mut gone: HashSet<String> = HashSet::new();
        let mut changes = 0;
        // A chapter's heading is never a name, whoever's entry it is.
        for e in &all {
            let vi = e.names.get(WIKI_LANG).map(String::as_str).unwrap_or("");
            if chapter_heading(&e.name) || (!vi.is_empty() && chapter_heading(vi)) {
                changes += self.remove(&e.uid, &mut gone).await?;
            }
        }
        // Nor is a chapter's title, taken for a term while translating.
        let titles = repo.chapter_titles(novel_id).await?;
        for e in &all {
            let vi = e
                .names
                .get(WIKI_LANG)
                .map(|v| v.trim().to_lowercase())
                .unwrap_or_default();
            let title = titles.contains(&e.name.trim().to_lowercase())
                || (!vi.is_empty() && titles.contains(&vi));
            if !gone.contains(&e.uid) && (numbered(&e.name) || (title_kind(&e.kind) && title)) {
                changes += self.remove(&e.uid, &mut gone).await?;
            }
        }
        if repo.book_lang(novel_id).await.is_ok_and(|l| l != "vi") {
            changes += self.raw_names_first(&all, &mut gone).await?;
        }
        let all = repo.entries(novel_id).await?;
        for e in all.iter().filter(|e| e.source == "ai") {
            if gone.contains(&e.uid) {
                continue;
            }
            // Judged by the Vietnamese name when there is one (the raw one may be Chinese).
            let translated = e
                .names
                .get(WIKI_LANG)
                .or_else(|| e.names.values().next())
                .map(String::as_str)
                .unwrap_or("");
            if !proper_noun(&e.name, translated) {
                changes += self.remove(&e.uid, &mut gone).await?;
                continue;
            }
            let owner = all.iter().find(|o| {
                o.uid != e.uid && !gone.contains(&o.uid) && o.aliases.iter().any(|a| a == &e.name)
            });
            if let Some(o) = owner {
                changes += self.merge_into(e, o, &mut gone).await;
            }
        }
        Ok(changes)
    }

    /// A Vietnamese name kept as the original of a book that is not Vietnamese gives way
    /// to the original among its aliases; the entry that already has it takes it in.
    async fn raw_names_first(
        &self,
        all: &[WikiEntry],
        gone: &mut HashSet<String>,
    ) -> Result<usize, AppError> {
        let mut changes = 0;
        for e in all {
            let Some(raw) = raw_alias(&e.name, &e.aliases) else {
                continue;
            };
            if gone.contains(&e.uid) {
                continue;
            }
            let other = all
                .iter()
                .find(|o| o.uid != e.uid && o.name.trim() == raw && !gone.contains(&o.uid));
            if let Some(o) = other {
                if o.kind == e.kind {
                    changes += self.merge_into(e, o, gone).await;
                }
                continue;
            }
            let mut names = e.names.clone();
            names
                .entry(WIKI_LANG.to_string())
                .or_insert_with(|| e.name.clone());
            let mut aliases: Vec<String> = e
                .aliases
                .iter()
                .filter(|a| a.trim() != raw)
                .cloned()
                .collect();
            aliases.push(e.name.clone());
            let aliases = kept_aliases(&aliases, raw, &names, &e.blocked);
            // A removed entry may hold the name: it stays as it is then.
            let renamed = self
                .repo()
                .rename_entry(&e.uid, raw, &names, &aliases, now_ms())
                .await?;
            changes += renamed as usize;
        }
        Ok(changes)
    }

    /// Takes out of every entry the aliases that are only a piece of its longer name
    /// ("Minh" of "Cố Tông Minh"). Returns the entries changed.
    pub async fn drop_pieces_all(&self) -> Result<usize, AppError> {
        let mut books = BTreeSet::new();
        for (book, e) in self.repo().every_entry().await? {
            let kept = kept_aliases(&e.aliases, &e.name, &e.names, &e.blocked);
            if kept != e.aliases {
                self.repo()
                    .set_aliases(&e.uid, &kept, &e.blocked, e.updated_at)
                    .await?;
                books.insert(book);
            }
        }
        self.reindex_all(&books).await;
        Ok(books.len())
    }

    /// Writes the wiki in Vietnamese only: relations kept as English codes become a type
    /// or "liên quan đến", and original names in notes and descriptions the entries'
    /// Vietnamese ones. Returns the rows changed.
    pub async fn tidy_vi_all(&self) -> Result<usize, AppError> {
        let repo = self.repo();
        let mut changed = 0;
        for book in repo.wiki_books().await? {
            let all = repo.entries(book).await?;
            for r in repo.relations(book).await? {
                let mut labels = r.labels.clone();
                let mut kind = r.kind.clone();
                if !REL_TYPES.contains(&kind.as_str()) {
                    let shown = labels
                        .get(WIKI_LANG)
                        .cloned()
                        .unwrap_or_else(|| kind.clone());
                    if let Some(t) = rel_type(&shown) {
                        kind = t.to_string();
                        labels.clear();
                    } else if english_rel(&shown) {
                        labels.insert(WIKI_LANG.to_string(), REL_VI_OTHER.to_string());
                    }
                }
                let note = names_in_vi(&all, &r.note);
                let done = repo
                    .set_relation_words(&r.uid, &kind, &labels, &note)
                    .await?;
                changed += done as usize;
            }
            for e in &all {
                let Some(sum) = e.summaries.get(WIKI_LANG) else {
                    continue;
                };
                let fixed = names_in_vi(&all, sum);
                if &fixed != sum {
                    let mut summaries = e.summaries.clone();
                    summaries.insert(WIKI_LANG.to_string(), fixed);
                    repo.set_entry_words(&e.uid, &e.names, &summaries, None)
                        .await?;
                    changed += 1;
                }
            }
        }
        Ok(changed)
    }

    /// Cleans the common nouns older versions let in: aliases such as "tên này", "hắn"
    /// of every entry, translated names such as "đường" of the AI's entries, then the
    /// AI's entries that are not proper nouns (`tidy_all`). Returns the entries changed.
    pub async fn drop_common_all(&self) -> Result<usize, AppError> {
        let mut books = BTreeSet::new();
        let mut changed = 0;
        for (book, e) in self.repo().every_entry().await? {
            let aliases = proper_aliases(e.aliases.clone());
            let mut names = e.names.clone();
            if e.source == "ai" {
                names.retain(|_, v| !common_noun(v));
            }
            if aliases == e.aliases && names == e.names {
                continue;
            }
            let at = now_ms();
            self.repo()
                .set_aliases(&e.uid, &aliases, &e.blocked, at)
                .await?;
            self.repo()
                .set_entry_words(&e.uid, &names, &e.summaries, Some(at))
                .await?;
            books.insert(book);
            changed += 1;
        }
        self.reindex_all(&books).await;
        self.tidy_all().await?;
        Ok(changed)
    }

    async fn remove(&self, uid: &str, gone: &mut HashSet<String>) -> Result<usize, AppError> {
        self.repo()
            .remove_entries(&[uid.to_string()], now_ms())
            .await?;
        gone.insert(uid.to_string());
        Ok(1)
    }

    /// Merges `from` into `into`; 1 when it went through.
    async fn merge_into(
        &self,
        from: &WikiEntry,
        into: &WikiEntry,
        gone: &mut HashSet<String>,
    ) -> usize {
        match self.merge.merge(&from.uid, &into.uid, false).await {
            Ok(_) => {
                gone.insert(from.uid.clone());
                1
            }
            Err(_) => 0,
        }
    }

    async fn reindex_all(&self, books: &BTreeSet<i64>) {
        for book in books {
            self.reindex(*book).await;
        }
    }

    /// The names table the translation reads leaves out what went.
    // why: a failed rebuild only leaves stale names to find; it must not stop the upgrade.
    async fn reindex(&self, book: i64) {
        let _ = self.merge.names().reindex(book, WIKI_LANG).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::WikiReader;
    use crate::modules::wiki::{WikiMeta, WikiRelation};
    use crate::testing::{
        FakeChapterFactsRepo, FakeNameIndex, FakeTranslationRewriter, FakeWikiRepo,
    };
    use std::collections::BTreeMap;

    type Service = WikiUpgradeService<
        FakeWikiRepo,
        FakeChapterFactsRepo,
        FakeNameIndex,
        FakeTranslationRewriter,
    >;

    fn service(repo: FakeWikiRepo) -> Service {
        WikiUpgradeService::new(WikiMergeService::new(
            repo,
            FakeChapterFactsRepo::default(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        ))
    }

    fn entry(uid: &str, kind: &str, name: &str, vi: &str, aliases: &[&str]) -> WikiEntry {
        WikiEntry {
            uid: uid.into(),
            kind: kind.into(),
            name: name.into(),
            names: if vi.is_empty() {
                BTreeMap::new()
            } else {
                BTreeMap::from([("vi".to_string(), vi.to_string())])
            },
            aliases: aliases.iter().map(|a| a.to_string()).collect(),
            blocked: vec![],
            summaries: BTreeMap::new(),
            rank: None,
            meta: WikiMeta::default(),
            first_chapter: None,
            first_chapter_shown: None,
            source: "ai".into(),
            updated_at: 1,
        }
    }

    async fn names(s: &Service) -> Vec<String> {
        let mut v: Vec<String> = s
            .repo()
            .entries(1)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        v.sort();
        v
    }

    #[tokio::test]
    async fn tidy_drops_headings_titles_and_common_nouns_and_merges_aliases() {
        let s = service(
            FakeWikiRepo::default()
                .in_lang("zh")
                .with(entry("h", "term", "Chương 12", "", &[]))
                .with(entry("t", "term", "Kẻ Ra Đi", "", &[]))
                .with_title("kẻ ra đi")
                .with(entry("c", "term", "đường", "đường", &[]))
                .with(entry("l", "character", "林动", "Lâm Động", &["动哥"]))
                .with(entry("d", "character", "动哥", "Động ca", &[])),
        );
        assert!(s.tidy(1).await.unwrap() >= 4);
        assert_eq!(names(&s).await, ["林动"]);
    }

    #[tokio::test]
    async fn a_vietnamese_name_gives_way_to_the_original_in_a_foreign_book() {
        let s = service(FakeWikiRepo::default().in_lang("zh").with(entry(
            "l",
            "character",
            "Lâm Động",
            "",
            &["林动"],
        )));
        assert_eq!(s.tidy(1).await.unwrap(), 1);
        let e = &s.repo().entries(1).await.unwrap()[0];
        assert_eq!(e.name, "林动");
        assert_eq!(e.names.get("vi").map(String::as_str), Some("Lâm Động"));
        assert_eq!(e.aliases, ["Lâm Động"]);
    }

    #[tokio::test]
    async fn pieces_and_common_words_leave_the_aliases() {
        let s = service(FakeWikiRepo::default().with(entry(
            "m",
            "character",
            "Cố Tông Minh",
            "",
            &["Minh", "hắn", "Tông chủ Cố"],
        )));
        assert_eq!(s.drop_pieces_all().await.unwrap(), 1);
        assert_eq!(s.drop_common_all().await.unwrap(), 1);
        let e = &s.repo().entries(1).await.unwrap()[0];
        assert_eq!(e.aliases, ["Tông chủ Cố"]);
    }

    #[tokio::test]
    async fn english_relation_codes_and_original_names_become_vietnamese() {
        let repo = FakeWikiRepo::default()
            .with(entry("a", "character", "Seol-Hwi", "Tuyết Huy", &[]))
            .with(entry("b", "character", "Ah Ryeong", "A Linh", &[]))
            .with_relation("r", "a", "b", None);
        let s = service(repo);
        let free = BTreeMap::from([("vi".to_string(), "ally_of".to_string())]);
        s.repo()
            .set_relation_words("r", "ally_of", &free, "Seol-Hwi cứu Ah Ryeong.")
            .await
            .unwrap();
        assert!(s.tidy_vi_all().await.unwrap() >= 1);
        let r: WikiRelation = s.repo().relations(1).await.unwrap().remove(0);
        assert_eq!(r.note, "Tuyết Huy cứu A Linh.");
        assert!(
            REL_TYPES.contains(&r.kind.as_str())
                || r.labels.get("vi").map(String::as_str) == Some(REL_VI_OTHER)
        );
    }

    #[tokio::test]
    async fn an_up_to_date_file_needs_no_cleanup() {
        let s = service(FakeWikiRepo::default().with(entry("h", "term", "Chương 12", "", &[])));
        s.after_migration(COMMON_VERSION).await.unwrap();
        assert_eq!(names(&s).await, ["Chương 12"]);
        s.after_migration(0).await.unwrap();
        assert!(names(&s).await.is_empty());
    }
}
