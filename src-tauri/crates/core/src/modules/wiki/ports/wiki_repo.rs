use crate::modules::wiki::{EntryFields, NewRelation, WikiEntry, WikiMeta, WikiNote, WikiRelation};
use crate::shared::AppError;
use std::collections::{BTreeMap, HashSet};
use std::future::Future;

/// Outbound port: where book wikis are stored. Removed rows stay, for sync.
pub trait WikiRepo: Send + Sync {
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

    /// Removes the live ones of `uids` and their relations, all or none; returns how many.
    fn remove_entries(
        &self,
        uids: &[String],
        at: i64,
    ) -> impl Future<Output = Result<usize, AppError>> + Send;

    fn remove_relation(
        &self,
        uid: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Entry `uid`, removed or not, with its book.
    fn entry(
        &self,
        uid: &str,
    ) -> impl Future<Output = Result<Option<(i64, WikiEntry)>, AppError>> + Send;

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

    /// The uid of the book's entry named `name`, removed or not.
    fn entry_named(
        &self,
        novel_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<Option<String>, AppError>> + Send;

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

    /// The entry with `name` as its name or an alias, in the book's source language, with
    /// whether it was removed. A live one wins, then one named so over an alias.
    fn entry_by_name(
        &self,
        novel_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<Option<(WikiEntry, bool)>, AppError>> + Send;

    /// Keeps an entry's description as of a chapter.
    fn put_note(&self, note: &WikiNote) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Whether `name` is a chapter's title: a paragraph right after a heading paragraph.
    fn is_chapter_title(
        &self,
        novel_id: i64,
        name: &str,
    ) -> impl Future<Output = Result<bool, AppError>> + Send;

    /// Moves `from`'s live relations onto `into`; those linking the two, or that `into`
    /// already has, are removed instead.
    fn move_relations(
        &self,
        from: &str,
        into: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Moves `from`'s notes onto `into`, where `into` has none for that chapter.
    fn move_notes(
        &self,
        from: &str,
        into: &str,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    fn set_first_chapter(
        &self,
        uid: &str,
        first_chapter: Option<i64>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Whether translating the book updates its wiki.
    fn set_auto(
        &self,
        novel_id: i64,
        auto: bool,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Keeps (or clears) the book's last learning error.
    fn set_error(
        &self,
        novel_id: i64,
        error: Option<&str>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// The book's language for its wiki: the one the AI found when it looked, else the
    /// import's; blank for a missing book.
    fn book_lang(&self, novel_id: i64) -> impl Future<Output = Result<String, AppError>> + Send;

    /// The language the book's original names are written in: the one the AI found
    /// (not "auto"), else the import's; blank for a missing book.
    fn names_lang(&self, novel_id: i64) -> impl Future<Output = Result<String, AppError>> + Send;

    /// Sets a level's place in its ladder and its meta; makes it the user's.
    fn set_level(
        &self,
        uid: &str,
        rank: i64,
        meta: &WikiMeta,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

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

    /// Gives a removed row's name up ("name #uid"), so a live entry can take it.
    fn free_name(&self, uid: &str, at: i64) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Records a merge suggestion set aside (`skip_key`); once is enough.
    fn add_skip(
        &self,
        novel_id: i64,
        key: &str,
        at: i64,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

    /// Writes an entry's names and descriptions per language; `at` None keeps its time.
    fn set_entry_words(
        &self,
        uid: &str,
        names: &BTreeMap<String, String>,
        summaries: &BTreeMap<String, String>,
        at: Option<i64>,
    ) -> impl Future<Output = Result<(), AppError>> + Send;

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

    fn assert_port<T: WikiRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
