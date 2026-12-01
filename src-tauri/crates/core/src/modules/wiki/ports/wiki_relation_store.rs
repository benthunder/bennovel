use crate::modules::wiki::NewRelation;
use crate::shared::AppError;
use std::collections::BTreeMap;
use std::future::Future;

/// Outbound port: writes the relations between wiki entries.
pub trait WikiRelationStore: Send + Sync {
    fn remove_relation(
        &self,
        uid: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Brings a relation back; a non-empty `note` replaces its note.
    fn revive_relation(
        &self,
        uid: &str,
        note: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Adds a relation and returns its new uid.
    fn insert_relation(
        &self,
        relation: &NewRelation,
        at: i64,
    ) -> impl Future<Output = Result<String, AppError>> + Send;

    /// Writes a free relation's words per language; `at` None keeps its time.
    fn set_relation_labels(
        &self,
        uid: &str,
        labels: &BTreeMap<String, String>,
        at: Option<i64>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiRelationStore>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
