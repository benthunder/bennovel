use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    /// No LLM is set up in Profile.
    #[error("llm-not-set")]
    NotSet,
    /// The API turned the key down (401/403).
    #[error("llm-auth: {0}")]
    Auth(String),
    /// The API could not be reached.
    #[error("llm-network: {0}")]
    Network(String),
    /// The API took longer than the read timeout to answer. Not tried again: the
    /// next try would most likely wait as long.
    #[error("llm-timeout")]
    Timeout,
    /// Any other answer than a reply (bad model name, rate limit…).
    #[error("llm-http {0}: {1}")]
    Http(u16, String),
    /// A reply without text.
    #[error("llm-empty")]
    Empty,
    /// The user paused or stopped the translation (queue.rs); the parts back so far
    /// are kept.
    #[error("llm-stopped")]
    Stopped,
    /// The text is already in the language asked for and that language is not
    /// Vietnamese: rewriting (polishing a text in its own language) is offered for
    /// Vietnamese only.
    #[error("llm-rewrite-vi-only")]
    RewriteViOnly,
    /// The reply stopped at the model's length limit (`finish_reason: length`); what
    /// came before it. Not tried again as it is: the caller asks for less instead.
    #[error("llm-other: the reply was cut off at the model's length limit")]
    Truncated(String),
    #[error("llm-other: {0}")]
    Other(String),
    #[error("llm-other: {0}")]
    Db(#[from] rusqlite::Error),
}

impl AiError {
    /// A reply cut off at the length limit taken as it is, for callers that make do
    /// with the start of it (as they did before it was told apart).
    pub fn keep_cut(r: Result<String, AiError>) -> Result<String, AiError> {
        match r {
            Err(AiError::Truncated(text)) => Ok(text),
            r => r,
        }
    }
}

impl Serialize for AiError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_its_message() {
        let json = serde_json::to_string(&AiError::Http(429, "slow down".into())).unwrap();
        assert_eq!(json, "\"llm-http 429: slow down\"");
    }

    #[test]
    fn keep_cut_keeps_the_start_of_a_cut_reply() {
        let cut = Err(AiError::Truncated("half".into()));
        assert_eq!(AiError::keep_cut(cut).unwrap(), "half");
    }
}
