use crate::modules::translate::{DraftText, Mark, PublishedText, TranslationRepo, Version};
use crate::shared::AppError;
use std::collections::HashMap;

type Key = (i64, String, String);

/// In-memory `TranslationRepo`: chapters of book 1 in reading order, published texts
/// and drafts by (chapter, lang, style), and fixed versions and marks.
#[derive(Default)]
pub struct FakeTranslationRepo {
    chapters: Vec<i64>,
    published: HashMap<Key, PublishedText>,
    drafts: HashMap<Key, DraftText>,
    versions: Vec<Version>,
    marks: Vec<Mark>,
}

fn key(chapter_id: i64, lang: &str, style: &str) -> Key {
    (chapter_id, lang.to_string(), style.to_string())
}

impl FakeTranslationRepo {
    pub fn with_chapters(mut self, ids: &[i64]) -> Self {
        self.chapters = ids.to_vec();
        self
    }

    pub fn with_published(
        mut self,
        chapter_id: i64,
        lang: &str,
        style: &str,
        text: PublishedText,
    ) -> Self {
        self.published.insert(key(chapter_id, lang, style), text);
        self
    }

    pub fn with_draft(
        mut self,
        chapter_id: i64,
        lang: &str,
        style: &str,
        title: &str,
        blocks: &[(i64, &str)],
    ) -> Self {
        let blocks = blocks.iter().map(|(p, b)| (*p, b.to_string())).collect();
        self.drafts
            .insert(key(chapter_id, lang, style), (title.into(), blocks));
        self
    }
}

impl TranslationRepo for FakeTranslationRepo {
    async fn chapter_at(&self, _novel_id: i64, index: usize) -> Result<Option<i64>, AppError> {
        Ok(self.chapters.get(index).copied())
    }

    async fn published(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Option<PublishedText>, AppError> {
        Ok(self.published.get(&key(chapter_id, lang, style)).cloned())
    }

    async fn draft(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Option<DraftText>, AppError> {
        Ok(self.drafts.get(&key(chapter_id, lang, style)).cloned())
    }

    async fn versions(&self, _novel_id: i64) -> Result<Vec<Version>, AppError> {
        Ok(self.versions.clone())
    }

    async fn marks(&self, _novel_id: i64) -> Result<Vec<Mark>, AppError> {
        Ok(self.marks.clone())
    }
}
