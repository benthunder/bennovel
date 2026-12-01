use super::WikiEntry;
use crate::shared::head;

/// Entries put in a learning or lookup request at most.
pub const CONTEXT_ENTRIES: usize = 40;
/// Text of a chapter the AI reads to learn from it, in characters.
const ORIGINAL_CHARS: usize = 12_000;
const TRANSLATED_CHARS: usize = 6_000;

/// The user message of a chapter learnt on its own: what the wiki knows of it
/// (`known`, as `mentioned` finds them), then its text and its translation.
pub(crate) fn learn_input(
    known: &[WikiEntry],
    lang: &str,
    original: &str,
    translated: &str,
) -> String {
    let vi = lang == "vi";
    let mut s = String::new();
    if !known.is_empty() {
        s.push_str(if vi {
            "Wiki đã có:\n"
        } else {
            "Already in the wiki:\n"
        });
        for e in known.iter().take(CONTEXT_ENTRIES) {
            s.push_str(&format!(
                "- {} ({}){}: {}\n",
                e.name,
                e.kind,
                e.names
                    .get(lang)
                    .map(|n| format!(" → {n}"))
                    .unwrap_or_default(),
                head(e.summary_in(lang), 160)
            ));
        }
        s.push('\n');
    }
    s.push_str(if vi {
        "Chương gốc:\n"
    } else {
        "Original chapter:\n"
    });
    s.push_str(&head(original, ORIGINAL_CHARS));
    if !translated.is_empty() {
        s.push_str(if vi {
            "\n\nBản tiếng Việt:\n"
        } else {
            "\n\nIts translation:\n"
        });
        s.push_str(&head(translated, TRANSLATED_CHARS));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wiki_entry;

    #[test]
    fn the_known_entries_go_before_the_text() {
        let lin = wiki_entry("lin", "character", "林动", "Lâm Động");
        let s = learn_input(&[lin], "vi", "林动笑了。", "Lâm Động cười.");
        assert!(s.starts_with("Wiki đã có:\n- 林动 (character) → Lâm Động: "));
        assert!(s.contains("Chương gốc:\n林动笑了。\n\nBản tiếng Việt:\nLâm Động cười."));
        assert_eq!(learn_input(&[], "en", "Hi.", ""), "Original chapter:\nHi.");
    }
}
