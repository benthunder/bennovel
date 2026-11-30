use crate::ai_kit::AiError;
use serde::Serialize;

/// The one error type of new code; sent to the UI as its message.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("library error: {0}")]
    Db(#[from] sea_orm::DbErr),
    #[error("library error: {0}")]
    Sqlite(#[from] rusqlite::Error),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_its_message() {
        let e = AppError::Db(sea_orm::DbErr::Custom("locked".into()));
        assert_eq!(
            serde_json::to_string(&e).unwrap(),
            "\"library error: Custom Error: locked\""
        );
    }

    #[test]
    fn ai_errors_keep_their_codes() {
        let e: AppError = AiError::NotSet.into();
        assert_eq!(e.to_string(), "llm-not-set");
    }
}
