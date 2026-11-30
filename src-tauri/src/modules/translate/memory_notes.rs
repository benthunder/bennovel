use bennovel_core::modules::cast::Cast;
use bennovel_core::modules::genre_terms::GenreTerms;
use bennovel_core::modules::global_wiki::GlobalHits;
use bennovel_core::modules::wiki::WikiRecall;
use serde::{Deserialize, Serialize};

/// What the book's memory recalled for a text, kept in the flow's state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryNotes {
    /// The genre's shared terms the text names (less the glossary's and global ones).
    pub genre_terms: GenreTerms,
    /// The rows of the user's global wiki the text names.
    pub global: GlobalHits,
    /// The proper nouns the text names and what the wiki knows of them.
    pub recall: WikiRecall,
    /// Genders, ages and forms of address found before.
    pub cast: Cast,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_notes_go_through_json() {
        let value = serde_json::to_value(MemoryNotes::default()).unwrap();
        let back: MemoryNotes = serde_json::from_value(value).unwrap();
        assert!(back.cast.prompt("x").is_empty());
    }
}
