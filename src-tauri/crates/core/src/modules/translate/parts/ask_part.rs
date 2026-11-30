use crate::ai_kit::{AiError, Chat};
use crate::modules::translate::reply_text::{half_by_size, join_replies, split_sentences_half};

/// The reply for `paras` as text. A reply cut off by the model's length limit is asked
/// again in two halves (a long paragraph is cut between sentences), and the halves'
/// replies are put back together.
pub fn ask_part(
    llm: &dyn Chat,
    prompt: &dyn Fn(&str) -> String,
    paras: &[&str],
) -> Result<String, AiError> {
    let text = paras.join("\n\n");
    match llm.chat(&prompt(&text), &text) {
        Err(AiError::Truncated(_)) if paras.len() > 1 => {
            let mid = half_by_size(paras);
            let a = ask_part(llm, prompt, &paras[..mid])?;
            let b = ask_part(llm, prompt, &paras[mid..])?;
            Ok(join_replies(&a, &b, "\n\n"))
        }
        Err(AiError::Truncated(partial)) => match split_sentences_half(paras[0]) {
            Some((x, y)) => {
                let a = ask_part(llm, prompt, &[x])?;
                let b = ask_part(llm, prompt, &[y])?;
                Ok(join_replies(&a, &b, " "))
            }
            None => Err(AiError::Truncated(partial)),
        },
        r => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FnChat;

    #[test]
    fn a_cut_reply_is_asked_again_in_halves() {
        let llm = FnChat::new(|_, user| match user.contains("\n\n") {
            true => Err(AiError::Truncated("cut".into())),
            false => Ok(format!("[{user}]")),
        });
        let reply = ask_part(&llm, &|_| "sys".into(), &["a", "b"]).unwrap();
        assert_eq!(reply, "[a]\n\n[b]");
        assert_eq!(llm.calls().len(), 3);
    }

    #[test]
    fn one_paragraph_that_cannot_be_cut_fails() {
        let llm = FnChat::new(|_, _| Err(AiError::Truncated("cut".into())));
        let err = ask_part(&llm, &|_| String::new(), &["short"]).unwrap_err();
        assert!(matches!(err, AiError::Truncated(_)));
    }
}
