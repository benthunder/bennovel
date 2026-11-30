use super::memory_notes::MemoryNotes;
use crate::library::{db, wiki};
use crate::modules::cast::cast_service;
use crate::modules::genre_terms;
use crate::modules::global_wiki::global_wiki_service;
use crate::modules::translate::settings_service;
use crate::modules::wiki::{learn_service, merge_service, recall_service};
use crate::shared::block_on_library;
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::global_wiki::GlobalHits;
use bennovel_core::modules::translate::reply_text::WIKI_MARK;
use bennovel_core::modules::translate::{BookMemory, MemoryAt};
use bennovel_core::modules::wiki::flows::learn_prompts::extract_prompt;
use bennovel_core::modules::wiki::{AiAnswer, WikiRecall, WIKI_LANG};
use bennovel_core::shared::AppError;
use rusqlite::Connection;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// `BookMemory` over the library's legacy stores (wiki with its vector search, cast,
/// genre terms, global wiki), until they move to SeaORM adapters.
pub struct LegacyBookMemory {
    db: PathBuf,
}

impl LegacyBookMemory {
    pub fn new(db: &Path) -> Self {
        Self {
            db: db.to_path_buf(),
        }
    }

    fn open(&self) -> Result<Connection, AppError> {
        Ok(db::open(&self.db).map_err(AiError::from)?)
    }

    /// The rows of the global wiki the text names, in the book's source language.
    fn global(&self, conn: &Connection, at: &MemoryAt, text: &str) -> Result<GlobalHits, AppError> {
        let src = wiki::book_src(conn, at.novel_id).map_err(AiError::from)?;
        block_on_library(&self.db, |db| async move {
            global_wiki_service(db).hits(text, &src, &at.lang).await
        })
    }

    /// What the book's wiki knows of the names `text` has.
    fn wiki_recall(&self, at: &MemoryAt, text: &str) -> Result<WikiRecall, AppError> {
        block_on_library(&self.db, |db| async move {
            recall_service(db, &self.db)
                .recall(at.novel_id, text, &at.lang)
                .await
        })
    }

    /// The wiki looked up again for a part, with what the text's recall found.
    fn fresh_recall(&self, at: &MemoryAt, notes: &MemoryNotes, part: &str) -> String {
        match self.wiki_recall(at, part) {
            Ok(r) => r.with(&notes.recall).prompt(part),
            Err(e) => {
                eprintln!("ai part recall: {e}");
                notes.recall.prompt(part)
            }
        }
    }
}

impl BookMemory for LegacyBookMemory {
    fn recall(
        &self,
        at: &MemoryAt,
        text: &str,
        genre: &str,
        glossary: &[(String, String)],
        _llm: Option<&dyn Chat>,
    ) -> Result<Value, AppError> {
        let cast = block_on_library(&self.db, |db| async move {
            cast_service(db).load(at.novel_id, text, &at.lang).await
        })?;
        let conn = self.open()?;
        let mut terms = genre_terms::load(genre, &at.lang).without(glossary);
        // Spellings the table has no exact match for, through its vector table.
        genre_terms::near(&mut terms, text);
        self.reindex(at.novel_id, &at.lang)?;
        let recall = self.wiki_recall(at, text)?;
        let global = self.global(&conn, at, text)?;
        let notes = MemoryNotes {
            genre_terms: terms.without(&global.pairs()),
            global,
            recall,
            cast,
        };
        serde_json::to_value(notes).map_err(|e| AppError::Other(e.to_string()))
    }

    fn hints(&self, at: &MemoryAt, notes: &Value, part: &str, fresh: bool) -> String {
        let notes: MemoryNotes = serde_json::from_value(notes.clone()).unwrap_or_default();
        let recall = match fresh {
            true => self.fresh_recall(at, &notes, part),
            false => notes.recall.prompt(part),
        };
        format!(
            "{}{}{recall}{}",
            notes.genre_terms.prompt(part),
            notes.global.prompt(part),
            notes.cast.prompt(part)
        )
    }

    fn facts_prompt(&self, genre: &str) -> String {
        extract_prompt(WIKI_LANG, WIKI_MARK, genre)
    }

    fn lookup(&self, at: &MemoryAt, _llm: &dyn Chat, name: &str) -> String {
        let found = block_on_library(&self.db, |db| async move {
            recall_service(db, &self.db)
                .lookup(at.novel_id, &at.lang, name)
                .await
        });
        match found {
            Ok(v) => v.to_string(),
            Err(e) => format!("{{\"error\": {}}}", Value::String(e.to_string())),
        }
    }

    fn keep_part(&self, at: &MemoryAt, facts: &str) {
        if let Err(e) = self.learn_part(at, facts) {
            eprintln!("ai wiki part: {e}");
        }
    }

    fn has_facts(&self, found: &[String]) -> bool {
        AiAnswer::any_in(found)
    }

    fn settled_names(
        &self,
        at: &MemoryAt,
        found: &[String],
    ) -> Result<Vec<(String, String)>, AppError> {
        block_on_library(&self.db, |db| async move {
            learn_service(db).settled_names(at.novel_id, found).await
        })
    }

    fn keep_found(&self, at: &MemoryAt, found: &[String]) -> Result<(), AppError> {
        block_on_library(&self.db, |db| async move {
            learn_service(db.clone())
                .keep_found(at.chapter_id, found)
                .await?;
            cast_service(db)
                .keep(at.novel_id, at.chapter_id, &at.lang, found)
                .await
        })?;
        Ok(())
    }

    /// A translated chapter into the book's wiki, then the names table follows and
    /// names it finds written two ways are merged. A failure is kept for the wiki
    /// screen and never fails the translation.
    fn learn(
        &self,
        at: &MemoryAt,
        llm: Arc<dyn Chat>,
        source: &str,
        translated: &str,
        found: &[String],
    ) -> Result<(), AppError> {
        let novel_id = at.novel_id;
        if !block_on_library(&self.db, |db| async move {
            learn_service(db).learns(novel_id).await
        })? {
            return Ok(());
        }
        let genre = block_on_library(&self.db, |db| async move {
            settings_service(db).prefs(novel_id).await
        })?
        .genre;
        let model = llm.clone();
        let learnt = block_on_library(&self.db, |db| async move {
            Arc::new(learn_service(db))
                .learn_translated(
                    model,
                    novel_id,
                    at.chapter_id,
                    WIKI_LANG,
                    &genre,
                    (source, translated),
                    found,
                )
                .await
        })
        .and_then(|n| {
            if self.reindex(novel_id, WIKI_LANG)? > 0 {
                block_on_library(&self.db, |db| async move {
                    merge_service(db, &self.db)
                        .merge_near(novel_id, WIKI_LANG)
                        .await
                })?;
            }
            Ok(n)
        });
        let error = learnt.err().map(|e| e.to_string());
        block_on_library(&self.db, |db| async move {
            learn_service(db)
                .note_error(novel_id, error.as_deref())
                .await
        })
    }
}

impl LegacyBookMemory {
    /// What one part of a chapter found, into the wiki right away; then the names table
    /// follows so the parts after it find those names.
    fn learn_part(&self, at: &MemoryAt, facts: &str) -> Result<usize, AppError> {
        let changes = block_on_library(&self.db, |db| async move {
            learn_service(db)
                .learn_part(at.novel_id, at.chapter_id, facts)
                .await
        })?;
        if changes > 0 {
            self.reindex(at.novel_id, WIKI_LANG)?;
            if at.lang != WIKI_LANG {
                self.reindex(at.novel_id, &at.lang)?;
            }
        }
        Ok(changes)
    }

    /// Brings the book's names table for `lang` in line with its wiki.
    fn reindex(&self, novel_id: i64, lang: &str) -> Result<usize, AppError> {
        block_on_library(&self.db, |db| async move {
            recall_service(db, &self.db).reindex(novel_id, lang).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{book, wiki_prompt};
    use bennovel_core::testing::FakeChat;
    use serde_json::json;

    fn memory(conn: &Connection) -> LegacyBookMemory {
        LegacyBookMemory::new(Path::new(conn.path().unwrap()))
    }

    fn at(novel_id: i64) -> MemoryAt {
        MemoryAt {
            novel_id,
            chapter_id: 10,
            lang: "vi".into(),
        }
    }

    fn set_auto(m: &LegacyBookMemory, novel_id: i64, auto: bool) {
        block_on_library(&m.db, |db| async move {
            learn_service(db).set_auto(novel_id, auto).await
        })
        .unwrap();
    }

    fn entries(
        m: &LegacyBookMemory,
        novel_id: i64,
    ) -> Vec<bennovel_core::modules::wiki::WikiEntry> {
        block_on_library(&m.db, |db| async move {
            learn_service(db).entries(novel_id).await
        })
        .unwrap()
    }

    #[test]
    fn learns_a_translated_chapter_once() {
        let (conn, novel) = book("memory-learn");
        let m = memory(&conn);
        set_auto(&m, novel, true);
        let llm = Arc::new(FakeChat::new(vec![
            FakeChat::tool_calls(&[
                (
                    "wiki_upsert",
                    json!({ "name": "林动", "kind": "character", "translated": "Lâm Động" }),
                ),
                (
                    "wiki_upsert",
                    json!({ "name": "道宗", "kind": "faction", "translated": "Đạo Tông" }),
                ),
                (
                    "wiki_relate",
                    json!({ "from": "林动", "to": "道宗", "relation": "đệ tử của" }),
                ),
            ]),
            json!("DONE"),
        ]));
        let text = ("林动 来到 道宗。", "Lâm Động đến Đạo Tông.");
        m.learn(&at(novel), llm.clone(), text.0, text.1, &[])
            .unwrap();
        let all = entries(&m, novel);
        let lin = all.iter().find(|e| e.name == "林动").unwrap();
        assert_eq!(lin.names.get("vi").map(String::as_str), Some("Lâm Động"));
        assert_eq!(lin.first_chapter, Some(1));
        assert_eq!(all.len(), 2);
        // A chapter is read once.
        m.learn(&at(novel), llm.clone(), text.0, "", &[]).unwrap();
        assert_eq!(llm.calls().len(), 2);
    }

    #[test]
    fn a_name_keeps_its_first_translation_and_the_chapter_follows_it() {
        let (conn, novel) = book("memory-firstname");
        let m = memory(&conn);
        set_auto(&m, novel, true);
        let first =
            r#"{"entries": [{"name": "地魔", "kind": "character", "translated": "Địa Ma"}]}"#;
        let other =
            r#"{"entries": [{"name": "地魔", "kind": "character", "translated": "Quỷ Đất"}]}"#;
        assert_eq!(m.learn_part(&at(novel), first).unwrap(), 1);
        // The next part finds it in the wiki before it is sent.
        let prompt = wiki_prompt(&conn, novel, "地魔 gầm lên.");
        assert!(prompt.contains("Địa Ma"), "{prompt}");
        // A part that ran at the same time wrote it its own way: the wiki keeps the first.
        m.keep_part(&at(novel), other);
        assert_eq!(entries(&m, novel)[0].names["vi"], "Địa Ma");
        let pairs = m.settled_names(&at(novel), &[other.to_string()]).unwrap();
        assert_eq!(pairs, vec![("Quỷ Đất".to_string(), "Địa Ma".to_string())]);
        assert!(m.has_facts(&[other.to_string()]));
        // With the wiki off nothing goes in.
        set_auto(&m, novel, false);
        let more =
            r#"{"entries": [{"name": "天魔", "kind": "character", "translated": "Thiên ma"}]}"#;
        assert_eq!(m.learn_part(&at(novel), more).unwrap(), 0);
    }
}
