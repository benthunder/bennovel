use crate::modules::wiki::{ChapterFactsRepo, KeptFacts};
use crate::shared::AppError;
use std::sync::Mutex;

/// In-memory `ChapterFactsRepo` for book 1; chapter `n` has id `n`.
#[derive(Default)]
pub struct FakeChapterFactsRepo {
    kept: Mutex<Vec<KeptFacts>>,
    learnt: Mutex<Vec<i64>>,
}

impl FakeChapterFactsRepo {
    /// Facts kept for chapter `chapter_id` in `lang`.
    pub fn with_facts(self, chapter_id: i64, lang: &str, found: &[&str]) -> Self {
        self.kept.lock().unwrap().push(KeptFacts {
            chapter_id,
            lang: lang.into(),
            found: found.iter().map(|f| f.to_string()).collect(),
        });
        self
    }

    /// Chapters marked read, in order.
    pub fn learnt_chapters(&self) -> Vec<i64> {
        self.learnt.lock().unwrap().clone()
    }

    fn is_learnt(&self, chapter_id: i64) -> bool {
        self.learnt.lock().unwrap().contains(&chapter_id)
    }
}

impl ChapterFactsRepo for FakeChapterFactsRepo {
    async fn pending_books(&self) -> Result<Vec<i64>, AppError> {
        let kept = self.kept.lock().unwrap();
        let pending = kept.iter().any(|k| !self.is_learnt(k.chapter_id));
        Ok(if pending { vec![1] } else { vec![] })
    }

    async fn kept(&self, _novel_id: i64) -> Result<Vec<KeptFacts>, AppError> {
        let mut kept: Vec<KeptFacts> = self
            .kept
            .lock()
            .unwrap()
            .iter()
            .filter(|k| !self.is_learnt(k.chapter_id))
            .cloned()
            .collect();
        kept.sort_by_key(|k| k.chapter_id);
        Ok(kept)
    }

    async fn facts_in(
        &self,
        _novel_id: i64,
        lang: &str,
    ) -> Result<Vec<(i64, Vec<String>)>, AppError> {
        let mut out: Vec<(i64, Vec<String>)> = self
            .kept
            .lock()
            .unwrap()
            .iter()
            .filter(|k| k.lang == lang)
            .map(|k| (k.chapter_id, k.found.clone()))
            .collect();
        out.sort_by_key(|(n, _)| *n);
        Ok(out)
    }

    async fn keep(
        &self,
        chapter_id: i64,
        lang: &str,
        found: &[String],
        _at: i64,
    ) -> Result<(), AppError> {
        let mut kept = self.kept.lock().unwrap();
        kept.retain(|k| !(k.chapter_id == chapter_id && k.lang == lang));
        kept.push(KeptFacts {
            chapter_id,
            lang: lang.into(),
            found: found.to_vec(),
        });
        Ok(())
    }

    async fn learnt(&self, chapter_id: i64) -> Result<bool, AppError> {
        Ok(self.is_learnt(chapter_id))
    }

    async fn mark_learnt(&self, chapter_id: i64, _at: i64) -> Result<(), AppError> {
        if !self.is_learnt(chapter_id) {
            self.learnt.lock().unwrap().push(chapter_id);
        }
        Ok(())
    }

    async fn chapter_number(&self, chapter_id: i64) -> Result<Option<i64>, AppError> {
        Ok(Some(chapter_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_learnt_chapter_is_no_longer_pending() {
        let repo = FakeChapterFactsRepo::default().with_facts(2, "vi", &["{}"]);
        assert_eq!(repo.pending_books().await.unwrap(), vec![1]);
        repo.mark_learnt(2, 0).await.unwrap();
        assert!(repo.pending_books().await.unwrap().is_empty());
        assert!(repo.kept(1).await.unwrap().is_empty());
    }
}
