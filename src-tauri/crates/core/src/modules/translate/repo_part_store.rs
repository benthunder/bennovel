use super::parts::PartStore;
use super::reply_text::IMAGE_MARK;
use super::{ChapterVersion, DraftPart, PartCacheRepo, TranslationRepo};
use crate::shared::{now_ms, AppError};
use std::sync::Mutex;

/// A chapter's part replies kept in the part cache, and its draft written as the parts
/// come back, with the original's pictures put in with the first part placed.
pub struct RepoPartStore<'a, T: TranslationRepo, P: PartCacheRepo> {
    texts: &'a T,
    parts: &'a P,
    at: ChapterVersion,
    /// Stands in as the draft's title until the chapter is published with its own.
    title: String,
    /// The original's pictures and their positions, still to put in.
    pictures: Mutex<Vec<(usize, String)>>,
}

impl<'a, T: TranslationRepo, P: PartCacheRepo> RepoPartStore<'a, T, P> {
    pub fn new(
        texts: &'a T,
        parts: &'a P,
        at: ChapterVersion,
        title: &str,
        paragraphs: &[String],
    ) -> Self {
        let pictures = paragraphs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.starts_with(IMAGE_MARK))
            .map(|(i, p)| (i, p.clone()))
            .collect();
        Self {
            texts,
            parts,
            at,
            title: title.to_string(),
            pictures: Mutex::new(pictures),
        }
    }
}

impl<T: TranslationRepo, P: PartCacheRepo> PartStore for RepoPartStore<'_, T, P> {
    async fn get(&self, key: &str) -> Result<Option<String>, AppError> {
        self.parts.part(&self.at, key).await
    }

    async fn put(&self, key: &str, reply: &str) -> Result<(), AppError> {
        self.parts.put_part(&self.at, key, reply, now_ms()).await
    }

    /// The row is a draft until the chapter is published; one already published (a
    /// chapter translated again) is left as it is until the save replaces it.
    async fn place(&self, start: usize, blocks: &[String]) -> Result<(), AppError> {
        let pictures = self.pictures.lock().unwrap().clone();
        let part = DraftPart {
            at: self.at.clone(),
            title: self.title.clone(),
            start,
            blocks: blocks.to_vec(),
            pictures,
        };
        if self.texts.place_draft(&part).await? {
            self.pictures.lock().unwrap().clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{FakePartCacheRepo, FakeTranslationRepo};

    fn at() -> ChapterVersion {
        ChapterVersion {
            chapter_id: 1,
            lang: "vi".into(),
            style: "natural".into(),
        }
    }

    #[tokio::test]
    async fn keeps_replies_and_puts_the_pictures_in_with_the_first_part() {
        let (texts, parts) = (FakeTranslationRepo::default(), FakePartCacheRepo::default());
        let paragraphs = vec!["a".to_string(), "\u{FFFC}img".into(), "b".into()];
        let store = RepoPartStore::new(&texts, &parts, at(), "T", &paragraphs);
        store.put("k", "r").await.unwrap();
        assert_eq!(store.get("k").await.unwrap().as_deref(), Some("r"));
        store.place(0, &["A".into()]).await.unwrap();
        assert!(store.pictures.lock().unwrap().is_empty());
        store.place(2, &["B".into()]).await.unwrap();
        let (title, blocks) = texts.draft(1, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(title, "T");
        let blocks: Vec<&str> = blocks.iter().map(|(_, b)| b.as_str()).collect();
        assert_eq!(blocks, vec!["A", "\u{FFFC}img", "B"]);
    }
}
