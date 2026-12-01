use super::prompt_lines::rel_words;
use super::search_entries::search_entries;
use super::{NameIndex, WikiEntry, WikiRecall, WikiRepo};
use crate::shared::{head, name_phrases, AppError};
use serde_json::{json, Value};

/// A name is another spelling of a table's name closer than this (cosine distance).
const NEAR: f32 = 0.35;
/// A relation counts for a lookup closer than this.
const NEAR_RELATION: f32 = 0.5;

/// What a book's wiki tells a translation of the names in its text.
pub struct WikiRecallService<R: WikiRepo, N: NameIndex> {
    repo: R,
    names: N,
}

impl<R: WikiRepo, N: NameIndex> WikiRecallService<R, N> {
    pub fn new(repo: R, names: N) -> Self {
        Self { repo, names }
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

    /// The language the book's original names are written in.
    pub async fn names_lang(&self, novel_id: i64) -> Result<String, AppError> {
        self.repo.names_lang(novel_id).await
    }

    /// Brings the book's names table for `lang` in line with its wiki; returns the
    /// names given a vector.
    pub async fn reindex(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        self.names.reindex(novel_id, lang).await
    }

    /// The answer to `lookup_wiki`: the entries the wiki has under that name (by name,
    /// alias or translation; else the nearest name in the table), with their relations;
    /// else the relations whose words are nearest it, which say who or what it may be.
    pub async fn lookup(&self, novel_id: i64, lang: &str, query: &str) -> Result<Value, AppError> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(json!([]));
        }
        let all = self.repo.entries(novel_id).await?;
        let mut found = search_entries(all.clone(), q, 3);
        if found.is_empty() {
            found = self.near_entries(novel_id, lang, q).await?;
        }
        if found.is_empty() {
            let near: Vec<Value> = self
                .names
                .near_relations(novel_id, q, 5)
                .await?
                .into_iter()
                .filter(|(_, d)| *d < NEAR_RELATION)
                .map(|(r, _)| json!({ "relation": format!("{} {} {}", r.from, r.kind, r.to), "note": r.note }))
                .collect();
            return Ok(json!(near));
        }
        let rels = self.repo.relations(novel_id).await?;
        let name_of = |uid: &str| {
            all.iter()
                .find(|e| e.uid == uid)
                .map(|e| e.names.get(lang).cloned().unwrap_or(e.name.clone()))
                .unwrap_or_default()
        };
        let out: Vec<Value> = found
            .iter()
            .map(|e| {
                let lines: Vec<String> = rels
                    .iter()
                    .filter(|r| r.from_uid == e.uid || r.to_uid == e.uid)
                    .take(12)
                    .map(|r| {
                        let mut l = format!(
                            "{} {} {}",
                            name_of(&r.from_uid),
                            rel_words(r, lang),
                            name_of(&r.to_uid)
                        );
                        if !r.note.trim().is_empty() {
                            l.push_str(&format!(" ({})", head(r.note.trim(), 160)));
                        }
                        l
                    })
                    .collect();
                json!({
                    "name": e.name, "translated": e.names.get(lang), "kind": e.kind,
                    "aliases": e.aliases, "summary": e.summary_in(lang), "rank": e.rank,
                    "meta": e.meta, "relations": lines,
                })
            })
            .collect();
        Ok(json!(out))
    }

    /// The entries whose names in the table are nearest the phrases of `q`.
    async fn near_entries(
        &self,
        novel_id: i64,
        lang: &str,
        q: &str,
    ) -> Result<Vec<WikiEntry>, AppError> {
        let phrases = name_phrases(q);
        let mut found: Vec<WikiEntry> = Vec::new();
        for (name, d) in self
            .names
            .nearest(novel_id, lang, &phrases)
            .await?
            .into_iter()
            .flatten()
        {
            if d >= NEAR || found.iter().any(|f| f.uid == name.entry_uid) {
                continue;
            }
            if let Some((_, e)) = self.repo.entry(&name.entry_uid).await? {
                found.push(e);
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakeNameIndex, FakeWikiRepo};

    fn lin() -> WikiEntry {
        WikiEntry {
            uid: "a".into(),
            kind: "character".into(),
            name: "林动".into(),
            names: [("vi".to_string(), "Lâm Động".to_string())].into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn recalls_the_book_s_live_entries() {
        let repo = FakeWikiRepo::default()
            .with(lin())
            .with_entry("林琅天", None)
            .with_relation("r", "林琅天", "a", None);
        let s = WikiRecallService::new(repo, FakeNameIndex::default());
        let text = "林动 看着 林琅天。";
        let p = s.recall(1, text, "vi").await.unwrap().prompt(text);
        assert!(p.contains("- 林动 → Lâm Động (nhân vật)"), "{p}");
        assert!(p.contains("Quan hệ:\n- 林琅天"), "{p}");
    }

    #[tokio::test]
    async fn looks_up_by_name_then_by_vector_then_by_relation() {
        let repo = FakeWikiRepo::default()
            .with(lin())
            .with_entry("林琅天", None)
            .with_relation("r", "林琅天", "a", None);
        let names = FakeNameIndex::default()
            .with_near("Lin Dong", "a", "林动", 0.1)
            .with_near("Far Away", "a", "林动", 0.9)
            .with_relation("Baek Ho", "master_of", "Seol", 0.2);
        let s = WikiRecallService::new(repo, names);
        let found = s.lookup(1, "vi", "Lâm Động").await.unwrap();
        assert_eq!(found[0]["name"], "林动");
        assert_eq!(found[0]["relations"][0], "林琅天 là bạn của Lâm Động");
        let near = s.lookup(1, "vi", "Lin Dong").await.unwrap();
        assert_eq!(near[0]["name"], "林动");
        let rel = s.lookup(1, "vi", "Far Away").await.unwrap();
        assert_eq!(rel[0]["relation"], "Baek Ho master_of Seol");
        assert_eq!(s.lookup(1, "vi", "  ").await.unwrap(), json!([]));
    }
}
