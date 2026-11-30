use super::memory_notes::MemoryNotes;
use crate::library::{db, wiki};
use crate::modules::cast::cast_service;
use crate::modules::genre_terms;
use crate::modules::global_wiki::global_wiki_service;
use crate::modules::wiki::recall_service;
use crate::shared::block_on_library;
use bennovel_core::ai_kit::{AiError, Chat};
use bennovel_core::modules::global_wiki::GlobalHits;
use bennovel_core::modules::translate::reply_text::WIKI_MARK;
use bennovel_core::modules::translate::{BookMemory, MemoryAt};
use bennovel_core::modules::wiki::WikiRecall;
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
            recall_service(db).recall(at.novel_id, text, &at.lang).await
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
        wiki::index_names(&conn, None, at.novel_id, &at.lang)?;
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
        wiki::extract_prompt(wiki::WIKI_LANG, WIKI_MARK, genre)
    }

    fn lookup(&self, at: &MemoryAt, llm: &dyn Chat, name: &str) -> String {
        let found = db::open(&self.db)
            .and_then(|conn| wiki::lookup(&conn, Some(llm), at.novel_id, &at.lang, name));
        match found {
            Ok(v) => v.to_string(),
            Err(e) => format!("{{\"error\": {}}}", Value::String(e.to_string())),
        }
    }

    fn keep_part(&self, at: &MemoryAt, facts: &str) {
        let r = wiki::learn_part(&self.db, at.novel_id, at.chapter_id, &at.lang, facts);
        if let Err(e) = r {
            eprintln!("ai wiki part: {e}");
        }
    }

    fn has_facts(&self, found: &[String]) -> bool {
        wiki::has_found(found)
    }

    fn settled_names(
        &self,
        at: &MemoryAt,
        found: &[String],
    ) -> Result<Vec<(String, String)>, AppError> {
        let conn = self.open()?;
        Ok(wiki::settled_names(&conn, at.novel_id, found).map_err(AiError::from)?)
    }

    fn keep_found(&self, at: &MemoryAt, found: &[String]) -> Result<(), AppError> {
        let conn = self.open()?;
        wiki::keep_found(&conn, at.chapter_id, wiki::WIKI_LANG, found).map_err(AiError::from)?;
        block_on_library(&self.db, |db| async move {
            cast_service(db)
                .keep(at.novel_id, at.chapter_id, &at.lang, found)
                .await
        })?;
        Ok(())
    }

    fn learn(
        &self,
        at: &MemoryAt,
        llm: Arc<dyn Chat>,
        source: &str,
        translated: &str,
        found: &[String],
    ) -> Result<(), AppError> {
        Ok(wiki::learn_quietly(
            &self.db,
            llm,
            at.novel_id,
            at.chapter_id,
            wiki::WIKI_LANG,
            source,
            translated,
            found,
        )?)
    }
}
