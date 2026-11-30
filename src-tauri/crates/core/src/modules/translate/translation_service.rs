use super::{AiDraft, Mark, Mode, Translated, TranslationRepo, Version};
use crate::shared::AppError;

/// Reading the AI texts saved for a book: a chapter, its draft, the versions and marks.
pub struct TranslationService<R: TranslationRepo> {
    repo: R,
}

impl<R: TranslationRepo> TranslationService<R> {
    pub fn new(repo: R) -> Self {
        Self { repo }
    }

    /// The id of the chapter at `index`; an error when the book has no such chapter.
    pub async fn chapter_id(&self, novel_id: i64, index: usize) -> Result<i64, AppError> {
        self.repo
            .chapter_at(novel_id, index)
            .await?
            .ok_or_else(|| AppError::Invalid(format!("chapter {index} does not exist")))
    }

    /// The chapter's published AI text; rewritten when it is in the book's language.
    pub async fn get(
        &self,
        chapter_id: i64,
        lang: &str,
        style: &str,
    ) -> Result<Option<Translated>, AppError> {
        let Some(found) = self.repo.published(chapter_id, lang, style).await? else {
            return Ok(None);
        };
        Ok(Some(Translated {
            title: found.title,
            paragraphs: found.paragraphs,
            mode: match found.source_lang == lang {
                true => Mode::Rewrite,
                false => Mode::Translate,
            },
            model: found.model,
        }))
    }

    /// `get` for the chapter at `index`.
    pub async fn chapter(
        &self,
        novel_id: i64,
        index: usize,
        lang: &str,
        style: &str,
    ) -> Result<Option<Translated>, AppError> {
        let id = self.chapter_id(novel_id, index).await?;
        self.get(id, lang, style).await
    }

    /// What the chapter at `index` has so far while it is translated.
    pub async fn draft(
        &self,
        novel_id: i64,
        index: usize,
        lang: &str,
        style: &str,
    ) -> Result<Option<AiDraft>, AppError> {
        let id = self.chapter_id(novel_id, index).await?;
        let found = self.repo.draft(id, lang, style).await?;
        Ok(found.map(|(title, blocks)| {
            let (positions, paragraphs) = blocks.into_iter().unzip();
            AiDraft {
                title,
                paragraphs,
                positions,
            }
        }))
    }

    pub async fn versions(&self, novel_id: i64) -> Result<Vec<Version>, AppError> {
        self.repo.versions(novel_id).await
    }

    pub async fn marks(&self, novel_id: i64) -> Result<Vec<Mark>, AppError> {
        self.repo.marks(novel_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::translate::PublishedText;
    use crate::testing::FakeTranslationRepo;

    fn text(source_lang: &str) -> PublishedText {
        PublishedText {
            title: "T".into(),
            paragraphs: vec!["p".into()],
            model: Some("m".into()),
            source_lang: source_lang.into(),
        }
    }

    #[tokio::test]
    async fn a_text_in_the_books_language_is_a_rewrite() {
        let repo = FakeTranslationRepo::default()
            .with_chapters(&[10, 11])
            .with_published(10, "vi", "natural", text("zh"))
            .with_published(11, "vi", "natural", text("vi"));
        let s = TranslationService::new(repo);
        let got = s.chapter(1, 0, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(
            (got.mode, got.paragraphs),
            (Mode::Translate, vec!["p".into()])
        );
        let got = s.chapter(1, 1, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(got.mode, Mode::Rewrite);
        assert!(s.chapter(1, 0, "en", "natural").await.unwrap().is_none());
        let missing = s.chapter(1, 5, "vi", "natural").await.unwrap_err();
        assert_eq!(missing.to_string(), "chapter 5 does not exist");
    }

    #[tokio::test]
    async fn a_draft_comes_with_the_positions_of_its_paragraphs() {
        let repo = FakeTranslationRepo::default()
            .with_chapters(&[10])
            .with_draft(10, "vi", "natural", "Nháp", &[(0, "a"), (3, "b")]);
        let s = TranslationService::new(repo);
        let d = s.draft(1, 0, "vi", "natural").await.unwrap().unwrap();
        assert_eq!(
            (d.positions, d.paragraphs),
            (vec![0, 3], vec!["a".into(), "b".into()])
        );
        assert!(s.draft(1, 0, "vi", "literal").await.unwrap().is_none());
    }
}
