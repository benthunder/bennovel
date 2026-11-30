use bennovel_core::shared::AppError;
use sea_orm::DbErr;

/// A SeaORM error as the core's error (the core doesn't know SeaORM).
pub fn db_err(e: DbErr) -> AppError {
    AppError::Db(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_message() {
        let e = db_err(DbErr::Custom("locked".into()));
        assert_eq!(e.to_string(), "library error: Custom Error: locked");
    }
}
