use crate::ai_kit::{AiError, Chat};
use crate::modules::translate::reply_text::split_paragraphs;
use std::sync::Mutex;

/// Answers like a translating model: a text already in the target language (`detect`
/// is the language of every text) comes back as "[re] …", any other as "[tr] …" in a
/// code fence. Records each (system, user) request.
pub struct FakeTranslator {
    pub detect: &'static str,
    pub calls: Mutex<Vec<(String, String)>>,
}

impl FakeTranslator {
    pub fn new(detect: &'static str) -> Self {
        Self {
            detect,
            calls: Mutex::new(Vec::new()),
        }
    }

    pub fn count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }

    /// The target language the prompt asks for, when the model finds the source itself.
    fn target(system: &str) -> Option<&'static str> {
        if system.contains("Tự xác định ngôn ngữ gốc") {
            Some("vi")
        } else if system.contains("Find the language of the user's text yourself") {
            Some("en")
        } else {
            None
        }
    }
}

impl Chat for FakeTranslator {
    fn chat(&self, system: &str, user: &str) -> Result<String, AiError> {
        self.calls
            .lock()
            .unwrap()
            .push((system.into(), user.into()));
        let rewrite = match Self::target(system) {
            Some(t) => t == self.detect,
            None => system.contains("editor") || system.contains("biên tập viên"),
        };
        let tag = if rewrite { "[re]" } else { "[tr]" };
        let text: Vec<String> = split_paragraphs(user)
            .iter()
            .map(|p| format!("{tag} {p}"))
            .collect();
        let text = text.join("\n\n");
        Ok(if rewrite {
            text
        } else {
            format!("```\n{text}\n```")
        })
    }

    fn model(&self) -> &str {
        "fake-1"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_unless_the_text_is_in_the_language_asked() {
        let llm = FakeTranslator::new("en");
        assert_eq!(
            llm.chat("Tự xác định ngôn ngữ gốc", "A.\n\nB.").unwrap(),
            "```\n[tr] A.\n\n[tr] B.\n```"
        );
        assert_eq!(
            llm.chat("Find the language of the user's text yourself", "A.")
                .unwrap(),
            "[re] A."
        );
        assert_eq!(llm.count(), 2);
    }
}
