use crate::modules::translate::reply_text::{clean, fit, reply_paragraphs, split_reply};

/// One request of `run_parts`.
pub enum Ask {
    /// Paragraphs of the chapter (blocks `start..` of it), with the end of the part
    /// before them.
    Part {
        start: usize,
        paras: Vec<String>,
        context: Option<String>,
    },
    /// The title's system prompt and the title.
    Title(String, String),
}

impl Ask {
    /// The text it sends, which keys its reply in the part store.
    pub fn text(&self) -> String {
        match self {
            Ask::Part { paras, .. } => paras.join("\n\n"),
            Ask::Title(_, text) => text.clone(),
        }
    }

    /// Where a part's `reply` goes in the chapter: its first block and one paragraph
    /// per block sent. None for the title.
    pub fn blocks(&self, reply: &str) -> Option<(usize, Vec<String>)> {
        match self {
            Ask::Part { start, paras, .. } => {
                let text = clean(split_reply(reply).0);
                Some((
                    *start,
                    fit(reply_paragraphs(&text, paras.len()), paras.len()),
                ))
            }
            Ask::Title(..) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_reply_fills_one_paragraph_per_block_sent() {
        let ask = Ask::Part {
            start: 3,
            paras: vec!["a".into(), "b".into()],
            context: None,
        };
        assert_eq!(ask.text(), "a\n\nb");
        assert_eq!(
            ask.blocks("Một.\n\nHai.\n\nBa."),
            Some((3, vec!["Một.".into(), "Hai.\nBa.".into()]))
        );
        assert_eq!(Ask::Title("p".into(), "T".into()).blocks("x"), None);
    }
}
