use crate::{BookError, BookSource, Section, SectionMeta};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// A book of `sections` one-paragraph sections ("part {index}") that counts its loads.
pub struct CountingBook {
    sections: usize,
    loads: Arc<AtomicUsize>,
}

impl CountingBook {
    pub fn new(sections: usize, loads: Arc<AtomicUsize>) -> Self {
        Self { sections, loads }
    }
}

impl BookSource for CountingBook {
    fn title(&self) -> Option<String> {
        None
    }
    fn sections(&self) -> Vec<SectionMeta> {
        (0..self.sections)
            .map(|_| SectionMeta {
                label: None,
                pages: None,
                number: None,
            })
            .collect()
    }
    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        Ok(Section {
            index,
            paragraphs: vec![format!("part {index}")],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_its_loads() {
        let loads = Arc::new(AtomicUsize::new(0));
        let mut book = CountingBook::new(2, loads.clone());
        assert_eq!(book.load(1).unwrap().paragraphs, ["part 1"]);
        assert_eq!(
            (book.sections().len(), loads.load(Ordering::SeqCst)),
            (2, 1)
        );
    }
}
