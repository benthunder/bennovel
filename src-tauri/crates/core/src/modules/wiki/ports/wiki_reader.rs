use crate::modules::wiki::{WikiEntry, WikiNote, WikiRelation};
use crate::shared::AppError;
use std::collections::HashSet;
use std::future::Future;

/// Outbound port: reads a book's wiki.
pub trait WikiReader: Send + Sync {
    /// Live entries by kind, then name.
    fn entries(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<WikiEntry>, AppError>> + Send;

    /// Live relations between live entries, oldest first.
    fn relations(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<Vec<WikiRelation>, AppError>> + Send;

    /// (translating updates the wiki, the last learning error); on, without one, when unset.
    fn state(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<(bool, Option<String>), AppError>> + Send;

    /// The book's notes by chapter.
    fn notes(&self, novel_id: i64) -> impl Future<Output = Result<Vec<WikiNote>, AppError>> + Send;

    /// Entry `uid`, removed or not, with its book.
    fn entry(
        &self,
        uid: &str,
    ) -> impl Future<Output = Result<Option<(i64, WikiEntry)>, AppError>> + Send;

    /// The kind of the relation from `from` to `to` named `words` (its kind or a label).
    fn relation_kind_named(
        &self,
        from: &str,
        to: &str,
        words: &str,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// (uid, removed) of the relation from `from` to `to` of `kind`.
    fn relation(
        &self,
        from: &str,
        to: &str,
        kind: &str,
    ) -> impl Future<Output = Result<Option<(String, bool)>, AppError>> + Send;

    /// The uid of the book's entry named `name`, removed or not.
    fn entry_named(
        &self,
        novel_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

    /// The entry with `name` as its name or an alias, in the book's source language, with
    /// whether it was removed. A live one wins, then one named so over an alias.
    fn entry_by_name(
        &self,
        novel_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<Option<(WikiEntry, bool)>, AppError>> + Send;

    /// Whether `name` is a chapter's title: a paragraph right after a heading paragraph.
    fn is_chapter_title(
        &self,
        novel_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<bool, AppError>> + Send;

    /// The book's language for its wiki: the one the AI found when it looked, else the
    /// import's; blank for a missing book.
    fn book_lang(&self, novel_id: i64) -> impl Future<Output = Result<String, AppError>> + Send;

    /// The language the book's original names are written in: the one the AI found
    /// (not "auto"), else the import's; blank for a missing book.
    fn names_lang(&self, novel_id: i64) -> impl Future<Output = Result<String, AppError>> + Send;

    /// The keys (`skip_key`) of the book's merge suggestions set aside.
    fn skips(
        &self,
        novel_id: i64,
    ) -> impl Future<Output = Result<HashSet<String>, AppError>> + Send;

    /// The book's row named `name` other than `uid`, with whether it is removed.
    fn name_holder(
        &self,
        novel_id: i64,
        name: &str,
        uid: &str,
    ) -> impl Future<Output = Result<Option<(String, bool)>, AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiReader>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
