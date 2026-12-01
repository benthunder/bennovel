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
    /// The user paused or stopped the translation (queue_runner.rs); the parts back so far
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
    /// The LLM can't be used now (not set up, refused key, no connection, busy or out
    /// of credit): queued work waits instead of failing.
    pub fn pauses(&self) -> bool {
        matches!(
            self,
            AiError::NotSet
                | AiError::Auth(_)
                | AiError::Network(_)
                | AiError::Timeout
                | AiError::Http(402 | 404 | 429 | 500..=599, _)
        )
    }

    /// Worth another try in a while: it pauses, but not for a missing setting or key.
    pub fn retry_later(&self) -> bool {
        self.pauses() && !matches!(self, AiError::NotSet | AiError::Auth(_))
    }

    /// The API or model does not take tools, so the JSON way is used instead.
    pub fn refuses_tools(&self) -> bool {
        match self {
            AiError::Http(400 | 404 | 405 | 422 | 501, _) => true,
            AiError::Other(m) => m == "tools-unsupported",
            _ => false,
        }
    }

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
    fn a_refusal_of_tools_is_told_apart() {
        assert!(AiError::Http(400, "tools".into()).refuses_tools());
        assert!(AiError::Other("tools-unsupported".into()).refuses_tools());
        assert!(!AiError::Http(429, "slow".into()).refuses_tools());
        assert!(!AiError::Network("down".into()).refuses_tools());
    }

    #[test]
    fn keep_cut_keeps_the_start_of_a_cut_reply() {
        let cut = Err(AiError::Truncated("half".into()));
        assert_eq!(AiError::keep_cut(cut).unwrap(), "half");
    }

    #[test]
    fn a_busy_server_pauses_and_is_tried_again_but_a_bad_key_is_not() {
        assert!(AiError::Http(503, String::new()).retry_later());
        assert!(AiError::Auth(String::new()).pauses());
        assert!(!AiError::Auth(String::new()).retry_later());
        assert!(!AiError::Empty.pauses());
        assert!(AiError::Http(429, String::new()).pauses());
        assert!(!AiError::Http(400, String::new()).pauses());
    }
}
