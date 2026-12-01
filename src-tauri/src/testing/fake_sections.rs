use bennovel_book_files::{image::Image, BookError, BookSource, Section, SectionMeta};

/// A book of sections, each with an optional label and its paragraphs; only
/// "a.png" is a picture it has.
pub struct FakeSections(pub Vec<(Option<&'static str>, Vec<&'static str>)>);

impl BookSource for FakeSections {
    fn title(&self) -> Option<String> {
        None
    }

    fn sections(&self) -> Vec<SectionMeta> {
        self.0
            .iter()
            .map(|(l, _)| SectionMeta {
                label: l.map(String::from),
                pages: None,
                number: None,
            })
            .collect()
    }

    fn load(&mut self, index: usize) -> Result<Section, BookError> {
        Ok(Section {
            index,
            paragraphs: self.0[index].1.iter().map(|p| p.to_string()).collect(),
        })
    }

    fn image(&mut self, key: &str) -> Result<Image, BookError> {
        match key {
            "a.png" => Ok(Image::sniff(b"\x89PNG".to_vec())),
            _ => Err(BookError::NoImage(key.into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_only_its_own_picture() {
        let mut book = FakeSections(vec![(Some("Một"), vec!["a"])]);
        assert_eq!(book.sections()[0].label.as_deref(), Some("Một"));
        assert_eq!(book.load(0).unwrap().paragraphs, ["a"]);
        assert!(book.image("a.png").is_ok() && book.image("b.png").is_err());
    }
}
