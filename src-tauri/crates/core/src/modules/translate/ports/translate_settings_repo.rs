use super::super::Prefs;
use crate::shared::AppError;
use std::future::Future;

/// Outbound port: a book's translation prefs and the library's own settings.
pub trait TranslateSettingsRepo: Send + Sync {
    /// The book's prefs, None when never set.
    fn prefs(&self, novel_id: i64) -> impl Future<Output = Result<Option<Prefs>, AppError>> + Send;

    /// Inserts or replaces the book's prefs as given.
    fn set_prefs(
        &self,
        novel_id: i64,
        prefs: &Prefs,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// A library setting by key, None when never set.
    fn setting(&self, key: &str) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// Inserts or replaces a library setting.
    fn set_setting(
        &self,
        key: &str,
        value: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeTranslateSettingsRepo;

    fn assert_port<T: TranslateSettingsRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeTranslateSettingsRepo::default());
    }
}
