use crate::modules::replace_rules::Rule;
use crate::shared::replace_words;

/// Names written over in a translation (find → replace, whole words, longest first),
/// as a merge writes the kept name where the merged ones stood.
pub struct RenameWords {
    rules: Vec<Rule>,
}

impl RenameWords {
    /// None when no rule changes anything.
    pub fn new(rules: &[Rule]) -> Option<Self> {
        let mut rules: Vec<Rule> = rules
            .iter()
            .filter(|r| !r.find.trim().is_empty() && r.find != r.replace)
            .cloned()
            .collect();
        rules.sort_by_key(|r| std::cmp::Reverse(r.find.chars().count()));
        (!rules.is_empty()).then_some(Self { rules })
    }

    /// `text` written over; None when nothing changed.
    pub fn fix(&self, text: &str) -> Option<String> {
        let mut out = None;
        for r in &self.rules {
            let now = out.as_deref().unwrap_or(text);
            if let Some(t) = replace_words(now, &r.find, &r.replace) {
                out = Some(t);
            }
        }
        out
    }

    /// A paragraph's sentences (a JSON array) written over; None when nothing changed
    /// or it is not one.
    pub fn fix_sentences(&self, content: &str) -> Option<String> {
        let sentences: Vec<String> = serde_json::from_str(content).ok()?;
        let mut any = false;
        let fixed: Vec<String> = sentences
            .into_iter()
            .map(|t| match self.fix(&t) {
                Some(f) => {
                    any = true;
                    f
                }
                None => t,
            })
            .collect();
        any.then(|| serde_json::to_string(&fixed).ok()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(find: &str, replace: &str) -> Rule {
        Rule {
            find: find.into(),
            replace: replace.into(),
        }
    }

    #[test]
    fn rules_that_change_nothing_make_none() {
        assert!(RenameWords::new(&[rule(" ", "x"), rule("a", "a")]).is_none());
    }

    #[test]
    fn the_longest_name_goes_first_and_whole_words_only() {
        let r = RenameWords::new(&[rule("Tuyết Hui", "Seol Hwi"), rule("Seol Hwi", "Tuyết Huy")])
            .unwrap();
        // "Tuyết Hui" became "Seol Hwi", then followed it; a longer word stays.
        assert_eq!(
            r.fix("Tuyết Hui đi, Tuyết Huiên ở lại.").as_deref(),
            Some("Tuyết Huy đi, Tuyết Huiên ở lại.")
        );
        assert_eq!(r.fix("Không ai."), None);
    }

    #[test]
    fn sentences_are_written_over_as_json() {
        let r = RenameWords::new(&[rule("Lâm Đông", "Lâm Động")]).unwrap();
        assert_eq!(
            r.fix_sentences(r#"["Lâm Đông cười.","Hắn đi."]"#)
                .as_deref(),
            Some(r#"["Lâm Động cười.","Hắn đi."]"#)
        );
        assert_eq!(r.fix_sentences(r#"["Hắn đi."]"#), None);
        assert_eq!(r.fix_sentences("pic1"), None);
    }
}
