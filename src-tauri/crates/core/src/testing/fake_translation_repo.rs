use crate::modules::translate::{
    ChapterVersion, DraftPart, DraftText, Mark, PublishedText, SavedText, SourceText,
    TranslationRepo, Version,
};
use crate::shared::AppError;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

/// A draft's title and its blocks by position.
type Draft = (String, BTreeMap<i64, String>);

/// In-memory `TranslationRepo`: chapters of one book in reading order, their sources,
/// published texts and drafts by version, and fixed versions and marks.
#[derive(Default)]
pub struct FakeTranslationRepo {
    chapters: Vec<i64>,
    sources: HashMap<i64, SourceText>,
    glossary: Vec<(String, String)>,
    published: Mutex<HashMap<ChapterVersion, PublishedText>>,
    drafts: Mutex<HashMap<ChapterVersion, Draft>>,
    versions: Vec<Version>,
    marks: Vec<Mark>,
}

fn at(chapter_id: i64, lang: &str, style: &str) -> ChapterVersion {
    ChapterVersion {
        chapter_id,
        lang: lang.into(),
        style: style.into(),
    }
}

impl FakeTranslationRepo {
    pub fn with_chapters(mut self, ids: &[i64]) -> Self {
        self.chapters = ids.to_vec();
        self
    }

    pub fn with_source(mut self, chapter_id: i64, title: &str, blocks: &[&str]) -> Self {
        let blocks = blocks
            .iter()
            .enumerate()
            .map(|(i, b)| (i as i64, b.to_string()))
            .collect();
        let text = SourceText {
            title: title.into(),
            blocks,
        };
        self.sources.insert(chapter_id, text);
        self
    }

    pub fn with_glossary(mut self, terms: &[(&str, &str)]) -> Self {
        self.glossary = terms
            .iter()
            .map(|(t, v)| (t.to_string(), v.to_string()))
            .collect();
        self
    }

    pub fn with_published(
        self,
        chapter_id: i64,
        lang: &str,
        style: &str,
        text: PublishedText,
    ) -> Self {
        let key = at(chapter_id, lang, style);
        self.published.lock().unwrap().insert(key, text);
        self
    }

    pub fn with_draft(
        self,
        chapter_id: i64,
        lang: &str,
        style: &str,
        title: &str,
        blocks: &[(i64, &str)],
    ) -> Self {
        let blocks = blocks.iter().map(|(p, b)| (*p, b.to_string())).collect();
        let key = at(chapter_id, lang, style);
        self.drafts
            .lock()
            .unwrap()
            .insert(key, (title.into(), blocks));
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
        let key = at(chapter_id, lang, style);
        Ok(self.published.lock().unwrap().get(&key).cloned())
    }

    async fn draft(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Option<DraftText>, AppError> {
        let key = at(chapter_id, lang, style);
        let drafts = self.drafts.lock().unwrap();
        Ok(drafts.get(&key).map(|(title, blocks)| {
            let blocks = blocks.iter().map(|(p, b)| (*p, b.clone())).collect();
            (title.clone(), blocks)
        }))
    }

    async fn positions(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Vec<i64>, AppError> {
        let key = at(chapter_id, lang, style);
        if let Some((_, blocks)) = self.drafts.lock().unwrap().get(&key) {
            return Ok(blocks.keys().copied().collect());
        }
        let published = self.published.lock().unwrap();
        Ok(published
            .get(&key)
            .map(|t| (0..t.paragraphs.len() as i64).collect())
            .unwrap_or_default())
    }

    async fn versions(&self, _novel_id: i64) -> Result<Vec<Version>, AppError> {
        Ok(self.versions.clone())
    }

    async fn marks(&self, _novel_id: i64) -> Result<Vec<Mark>, AppError> {
        Ok(self.marks.clone())
    }

    async fn source(&self, chapter_id: i64) -> Result<Option<SourceText>, AppError> {
        Ok(self.sources.get(&chapter_id).cloned())
    }

    async fn glossary(
        &self,
        _novel_id: i64,
        _lang: &str,
    ) -> Result<Vec<(String, String)>, AppError> {
        Ok(self.glossary.clone())
    }

    async fn save(&self, text: &SavedText) -> Result<(), AppError> {
        self.drafts.lock().unwrap().remove(&text.at);
        let saved = PublishedText {
            title: text.title.clone(),
            paragraphs: text.paragraphs.clone(),
            model: Some(text.model.clone()),
            source_lang: String::new(),
        };
        self.published
            .lock()
            .unwrap()
            .insert(text.at.clone(), saved);
        Ok(())
    }

    async fn patch_published(
        &self,
        at: &ChapterVersion,
        blocks: &[(i64, String)],
    ) -> Result<bool, AppError> {
        let mut published = self.published.lock().unwrap();
        let Some(text) = published.get_mut(at) else {
            return Ok(false);
        };
        for (position, block) in blocks.iter().filter(|(_, b)| !b.trim().is_empty()) {
            if let Some(p) = text.paragraphs.get_mut(*position as usize) {
                *p = block.clone();
            }
        }
        Ok(true)
    }

    async fn place_draft(&self, part: &DraftPart) -> Result<bool, AppError> {
        if self.published.lock().unwrap().contains_key(&part.at) {
            return Ok(false);
        }
        let mut drafts = self.drafts.lock().unwrap();
        let (_, blocks) = drafts
            .entry(part.at.clone())
            .or_insert_with(|| (part.title.clone(), BTreeMap::new()));
        let placed = part.pictures.iter().cloned().chain(
            part.blocks
                .iter()
                .enumerate()
                .map(|(k, b)| (part.start + k, b.clone())),
        );
        for (position, block) in placed {
            blocks.insert(position as i64, block);
        }
        Ok(true)
    }
}
