/// Which list of a wiki translation request the items go in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TranslateSection {
    Entries,
    Relations,
}

impl TranslateSection {
    /// The key the list goes under in the request and the reply.
    pub fn key(self) -> &'static str {
        match self {
            TranslateSection::Entries => "entries",
            TranslateSection::Relations => "relations",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_section_has_its_list() {
        assert_eq!(TranslateSection::Entries.key(), "entries");
        assert_eq!(TranslateSection::Relations.key(), "relations");
    }
}
