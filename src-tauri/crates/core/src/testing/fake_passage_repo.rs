use crate::modules::wiki::spelling::loose_ascii;
use crate::modules::wiki::{Paragraph, PassageRepo};
use crate::shared::AppError;

/// In-memory `PassageRepo`: paragraphs with their original and Vietnamese sentences;
/// chapter id `n` is chapter `n` in reading order.
#[derive(Default)]
pub struct FakePassageRepo {
    /// (paragraph, original, translation).
    paragraphs: Vec<(Paragraph, Vec<String>, Vec<String>)>,
}

impl FakePassageRepo {
    /// A paragraph of chapter `chapter` at `position`, as original and translation.
    pub fn with(mut self, chapter: i64, position: i64, raw: &[&str], vi: &[&str]) -> Self {
        let list = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let p = Paragraph {
            chapter_id: chapter,
            position,
            number: chapter,
            sentences: vec![],
        };
        self.paragraphs.push((p, list(raw), list(vi)));
        self
    }
}

impl PassageRepo for FakePassageRepo {
    async fn paragraphs_with(
        &self,
        _novel_id: i64,
        name: &str,
        raw: bool,
        first: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Paragraph>, AppError> {
        let flat = loose_ascii(name);
        let mut found: Vec<Paragraph> = self
            .paragraphs
            .iter()
            .map(|(p, r, v)| Paragraph {
                sentences: if raw { r.clone() } else { v.clone() },
                ..p.clone()
            })
            .filter(|p| {
                let text = p.sentences.join(" ");
                !text.is_empty() && (text.contains(name) || loose_ascii(&text).contains(&flat))
            })
            .collect();
        found.sort_by_key(|p| (Some(p.chapter_id) != first, p.number, p.position));
        found.truncate(limit);
        Ok(found)
    }

    async fn sentences_at(
        &self,
        chapter_id: i64,
        position: i64,
        raw: bool,
    ) -> Result<Vec<String>, AppError> {
        Ok(self
            .paragraphs
            .iter()
            .find(|(p, _, _)| p.chapter_id == chapter_id && p.position == position)
            .map(|(_, r, v)| if raw { r.clone() } else { v.clone() })
            .unwrap_or_default())
    }

    async fn chapter_at(&self, _novel_id: i64, index: usize) -> Result<Option<i64>, AppError> {
        Ok(Some(index as i64 + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn finds_paragraphs_by_name_with_the_first_chapter_first() {
        let repo = FakePassageRepo::default()
            .with(1, 0, &["Baek-ho waits."], &["Bạch Hổ chờ."])
            .with(2, 0, &["Baekho runs."], &["Bạch Hổ chạy."]);
        let found = repo
            .paragraphs_with(1, "Baek Ho", true, Some(2), 5)
            .await
            .unwrap();
        assert_eq!(
            found.iter().map(|p| p.chapter_id).collect::<Vec<_>>(),
            vec![2, 1]
        );
        assert_eq!(
            repo.sentences_at(1, 0, false).await.unwrap(),
            vec!["Bạch Hổ chờ."]
        );
    }
}
