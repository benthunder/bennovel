use crate::ai_kit::AiError;
use serde::Serialize;

/// The one error type of new code; sent to the UI as its message.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// A storage failure, as the outbound adapter reported it.
    #[error("library error: {0}")]
    Db(String),
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

/// Back to the AI error for legacy callers: an AI failure as it was, anything else as
/// its message.
impl From<AppError> for AiError {
    fn from(e: AppError) -> Self {
        match e {
            AppError::Ai(e) => e,
            e => AiError::Other(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_its_message() {
        let e = AppError::Db("locked".into());
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            "\"library error: locked\""
        );
    }

    #[test]
    fn ai_errors_keep_their_codes() {
        let e: AppError = AiError::NotSet.into();
        assert_eq!(e.to_string(), "llm-not-set");
    }

    #[test]
    fn an_app_error_turns_back_into_its_ai_error() {
        assert!(matches!(
            AiError::from(AppError::Ai(AiError::Empty)),
            AiError::Empty
        ));
        let other = AiError::from(AppError::Invalid("x".into()));
        assert!(matches!(other, AiError::Other(m) if m == "x"));
    }
}
