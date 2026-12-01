use crate::modules::books::{ImportSection, ImportSource, Picture};
use crate::shared::AppError;

/// `ImportSource` of chapters given as (label, paragraphs); can fail at one chapter.
pub struct FakeImportSource {
    chapters: Vec<(Option<String>, Vec<String>)>,
    pictures: Vec<String>,
    fail_at: Option<usize>,
}

impl FakeImportSource {
    pub fn new(chapters: &[(Option<&str>, &[&str])]) -> Self {
        let chapters = chapters
            .iter()
            .map(|(l, ps)| {
                (
                    l.map(String::from),
                    ps.iter().map(|p| p.to_string()).collect(),
                )
            })
            .collect();
        Self {
            chapters,
            pictures: Vec::new(),
            fail_at: None,
        }
    }

    /// Picture `key` can be read (a PNG).
    pub fn with_picture(mut self, key: &str) -> Self {
        self.pictures.push(key.into());
        self
    }

    /// Reading chapter `index` fails.
    pub fn failing_at(mut self, index: usize) -> Self {
        self.fail_at = Some(index);
        self
    }
}

impl ImportSource for FakeImportSource {
    fn title(&self) -> Option<String> {
        None
    }

    fn author(&self) -> Option<String> {
        None
    }

    fn description(&self) -> Option<String> {
        None
    }

    fn cover(&mut self) -> Option<Picture> {
        None
    }

    fn sections(&self) -> Vec<ImportSection> {
        self.chapters
            .iter()
            .map(|(label, _)| ImportSection {
                label: label.clone(),
                ..Default::default()
            })
            .collect()
    }

    fn load(&mut self, index: usize) -> Result<Vec<String>, AppError> {
        if self.fail_at == Some(index) {
            return Err(AppError::Other("broken chapter".into()));
        }
        Ok(self.chapters[index].1.clone())
    }

    fn section_title(&self, _index: usize) -> Option<String> {
        None
    }

    fn picture(&mut self, key: &str) -> Option<Picture> {
        self.pictures.iter().any(|k| k == key).then(|| Picture {
            mime: "image/png".into(),
            bytes: b"\x89PNG".to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fails_only_at_the_chapter_asked() {
        let mut s = FakeImportSource::new(&[(None, &["a"]), (None, &["b"])]).failing_at(1);
        assert!(s.load(0).is_ok());
        assert!(s.load(1).is_err());
    }
}
