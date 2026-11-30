use super::GlobalInput;
use crate::shared::AppError;

pub const GLOBAL_TYPES: &[&str] = &[
    "character",
    "place",
    "faction",
    "item",
    "level",
    "skill",
    "term",
    "other",
];

/// The stored values of a row: trimmed, languages lower-case, a known type.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalFields {
    pub source: String,
    pub dest: String,
    pub lang_source: String,
    pub lang_dest: String,
    pub kind: String,
    pub extra_info: String,
}

impl GlobalFields {
    /// Errors are codes the UI translates.
    pub fn from_input(input: &GlobalInput) -> Result<Self, AppError> {
        let f = Self {
            source: input.source.trim().into(),
            dest: input.dest.trim().into(),
            lang_source: input.lang_source.trim().to_lowercase(),
            lang_dest: input.lang_dest.trim().to_lowercase(),
            kind: kind_of(&input.kind).into(),
            extra_info: input.extra_info.trim().into(),
        };
        if f.source.is_empty() || f.dest.is_empty() {
            return Err(AppError::Invalid("global-wiki-empty".into()));
        }
        if f.lang_source.is_empty() || f.lang_dest.is_empty() {
            return Err(AppError::Invalid("global-wiki-lang".into()));
        }
        Ok(f)
    }
}

/// An unknown type is a term.
fn kind_of(kind: &str) -> &'static str {
    let k = kind.trim().to_ascii_lowercase();
    GLOBAL_TYPES
        .iter()
        .find(|x| **x == k)
        .copied()
        .unwrap_or("term")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(source: &str, dest: &str, ls: &str, kind: &str) -> GlobalInput {
        GlobalInput {
            source: source.into(),
            dest: dest.into(),
            lang_source: ls.into(),
            lang_dest: " VI ".into(),
            kind: kind.into(),
            extra_info: " note ".into(),
            ..Default::default()
        }
    }

    #[test]
    fn trims_and_lowercases() {
        let f = GlobalFields::from_input(&input(" Wudang ", " Võ Đang ", "EN", "Faction")).unwrap();
        assert_eq!(f.source, "Wudang");
        assert_eq!(f.dest, "Võ Đang");
        assert_eq!(f.lang_source, "en");
        assert_eq!(f.lang_dest, "vi");
        assert_eq!(f.kind, "faction");
        assert_eq!(f.extra_info, "note");
    }

    #[test]
    fn an_unknown_type_is_a_term() {
        let f = GlobalFields::from_input(&input("a", "b", "en", "spell")).unwrap();
        assert_eq!(f.kind, "term");
    }

    #[test]
    fn blank_names_or_languages_are_refused() {
        let e = GlobalFields::from_input(&input(" ", "b", "en", "")).unwrap_err();
        assert_eq!(e.to_string(), "global-wiki-empty");
        let e = GlobalFields::from_input(&input("a", "b", " ", "")).unwrap_err();
        assert_eq!(e.to_string(), "global-wiki-lang");
    }
}
