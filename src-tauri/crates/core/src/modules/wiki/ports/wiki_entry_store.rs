use crate::modules::wiki::{EntryFields, WikiMeta, WikiNote};
use crate::shared::AppError;
use std::collections::BTreeMap;
use std::future::Future;

/// Outbound port: writes a book's wiki entries and their notes.
pub trait WikiEntryStore: Send + Sync {
    /// Removes the live ones of `uids` and their relations, all or none; returns how many.
    fn remove_entries(
        &self,
        uids: &[String],
        at: i64,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    /// Writes an entry's aliases and unlinked words.
    fn set_aliases(
        &self,
        uid: &str,
        aliases: &[String],
        blocked: &[String],
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Writes only the unlinked words; not a change that syncs on its own.
    fn set_blocked(
        &self,
        uid: &str,
        blocked: &[String],
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Rewrites entry `uid` and brings it back if removed.
    fn update_entry(
        &self,
        uid: &str,
        fields: &EntryFields,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Adds an entry in the book's source language and returns its new uid.
    fn insert_entry(
        &self,
        novel_id: i64,
        fields: &EntryFields,
        first_chapter: Option<i64>,
        at: i64,
    ) -> impl Future<Output = Result<String, AppError>> + Send;

    /// Keeps an entry's description as of a chapter.
    fn put_note(&self, note: &WikiNote) -> impl Future<Output = Result<(), AppError>> + Send;

    fn set_first_chapter(
        &self,
        uid: &str,
        first_chapter: Option<i64>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Sets a level's place in its ladder and its meta; makes it the user's.
    fn set_level(
        &self,
        uid: &str,
        rank: i64,
        meta: &WikiMeta,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Gives a removed row's name up ("name #uid"), so a live entry can take it.
    fn free_name(&self, uid: &str, at: i64) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Writes an entry's names and descriptions per language; `at` None keeps its time.
    fn set_entry_words(
        &self,
        uid: &str,
        names: &BTreeMap<String, String>,
        summaries: &BTreeMap<String, String>,
        at: Option<i64>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiEntryStore>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
