use super::chapter_shown::chapter_shown;
use super::wiki_entry_row::WikiEntryRow;
use super::wiki_relation_row::WikiRelationRow;
use crate::entities::{
    ai_book, chapter, novel, segment, wiki_book, wiki_entry, wiki_merge_skip, wiki_note,
    wiki_relation,
};
use crate::{begin_write, db_err, new_uid};
use bennovel_core::modules::wiki::noun_rules::heading_paragraph;
use bennovel_core::modules::wiki::{
    EntryFields, NewRelation, WikiBookSettings, WikiEntry, WikiEntryStore, WikiMergeStore,
    WikiMeta, WikiNote, WikiReader, WikiRelation, WikiRelationStore,
};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{Expr, OnConflict, Query, SelectStatement};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
    Select,
};
use std::collections::{BTreeMap, HashSet};

/// `WikiRepo` on the library file through SeaORM.
pub struct SeaOrmWikiRepo {
    pub(super) db: DatabaseConnection,
}

impl SeaOrmWikiRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

/// Uids of `wiki_entries` matching `cond`, as a subquery.
fn entry_uids(cond: Condition) -> SelectStatement {
    Query::select()
        .column(wiki_entry::Column::Uid)
        .from(wiki_entry::Entity)
        .cond_where(cond)
        .to_owned()
}

/// Entries with the columns a `WikiEntry` needs and their chapter's shown number.
pub(super) fn entry_select() -> Select<wiki_entry::Entity> {
    use wiki_entry::Column as C;
    wiki_entry::Entity::find()
        .select_only()
        .columns([
            C::NovelId,
            C::Uid,
            C::Kind,
            C::Name,
            C::Names,
            C::Aliases,
            C::Summaries,
            C::FirstChapter,
            C::Source,
            C::UpdatedAt,
            C::Rank,
            C::Meta,
            C::Blocked,
        ])
        .expr_as(
            chapter_shown(
                (wiki_entry::Entity, C::NovelId),
                (wiki_entry::Entity, C::FirstChapter),
            ),
            "first_chapter_shown",
        )
}

/// The columns a save writes (JSON as text).
fn written(f: &EntryFields, at: i64) -> wiki_entry::ActiveModel {
    let text =
        |v: Result<String, serde_json::Error>, empty: &str| v.unwrap_or_else(|_| empty.into());
    wiki_entry::ActiveModel {
        kind: Set(f.kind.clone()),
        name: Set(f.name.clone()),
        names: Set(map_json(&f.names)),
        aliases: Set(json(&f.aliases)),
        summaries: Set(map_json(&f.summaries)),
        rank: Set(f.rank),
        source: Set(f.source.clone()),
        updated_at: Set(at),
        meta: Set(text(serde_json::to_string(&f.meta), "{}")),
        ..Default::default()
    }
}

/// Words per language as stored in a JSON text column.
pub(super) fn map_json(v: &BTreeMap<String, String>) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "{}".into())
}

/// A list as stored in a JSON text column.
pub(super) fn json(v: &[String]) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".into())
}

impl WikiReader for SeaOrmWikiRepo {
    async fn entries(&self, novel_id: i64) -> Result<Vec<WikiEntry>, AppError> {
        use wiki_entry::Column as C;
        let rows = entry_select()
            .filter(C::NovelId.eq(novel_id))
            .filter(C::Deleted.eq(false))
            .order_by_asc(C::Kind)
            .order_by_asc(C::Name)
            .into_model::<WikiEntryRow>()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(WikiEntry::from).collect())
    }

    async fn relations(&self, novel_id: i64) -> Result<Vec<WikiRelation>, AppError> {
        use wiki_relation::Column as C;
        let live = || entry_uids(Condition::all().add(wiki_entry::Column::Deleted.eq(false)));
        let rows = wiki_relation::Entity::find()
            .select_only()
            .columns([
                C::Uid,
                C::FromUid,
                C::ToUid,
                C::Kind,
                C::Note,
                C::FirstChapter,
                C::Labels,
            ])
            .expr_as(
                chapter_shown(
                    (wiki_relation::Entity, C::NovelId),
                    (wiki_relation::Entity, C::FirstChapter),
                ),
                "first_chapter_shown",
            )
            .filter(C::NovelId.eq(novel_id))
            .filter(C::Deleted.eq(false))
            .filter(C::FromUid.in_subquery(live()))
            .filter(C::ToUid.in_subquery(live()))
            .order_by_asc(C::Id)
            .into_model::<WikiRelationRow>()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(WikiRelation::from).collect())
    }

    async fn state(&self, novel_id: i64) -> Result<(bool, Option<String>), AppError> {
        let row = wiki_book::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map_or((true, None), |b| (b.auto, b.last_error)))
    }

    async fn notes(&self, novel_id: i64) -> Result<Vec<WikiNote>, AppError> {
        let book = entry_uids(Condition::all().add(wiki_entry::Column::NovelId.eq(novel_id)));
        let rows = wiki_note::Entity::find()
            .filter(wiki_note::Column::EntryUid.in_subquery(book))
            .order_by_asc(wiki_note::Column::Chapter)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|n| WikiNote {
                entry_uid: n.entry_uid,
                lang: n.lang,
                chapter: n.chapter,
                summary: n.summary,
            })
            .collect())
    }

    async fn entry(&self, uid: &str) -> Result<Option<(i64, WikiEntry)>, AppError> {
        let row = entry_select()
            .filter(wiki_entry::Column::Uid.eq(uid))
            .into_model::<WikiEntryRow>()
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|r| (r.novel_id, WikiEntry::from(r))))
    }

    async fn relation_kind_named(
        &self,
        from: &str,
        to: &str,
        words: &str,
    ) -> Result<Option<String>, AppError> {
        // Labels are JSON; a pair of entries has few relations, so they're matched here.
        let rows = self.between(from, to).await?;
        Ok(rows
            .into_iter()
            .find(|r| {
                r.kind == words
                    || serde_json::from_str::<BTreeMap<String, String>>(&r.labels)
                        .is_ok_and(|l| l.values().any(|v| v == words))
            })
            .map(|r| r.kind))
    }

    async fn relation(
        &self,
        from: &str,
        to: &str,
        kind: &str,
    ) -> Result<Option<(String, bool)>, AppError> {
        let rows = self.between(from, to).await?;
        Ok(rows
            .into_iter()
            .find(|r| r.kind == kind)
            .map(|r| (r.uid, r.deleted)))
    }

    async fn entry_named(&self, novel_id: i64, name: &str) -> Result<Option<String>, AppError> {
        wiki_entry::Entity::find()
            .select_only()
            .column(wiki_entry::Column::Uid)
            .filter(wiki_entry::Column::NovelId.eq(novel_id))
            .filter(wiki_entry::Column::Name.eq(name))
            .into_tuple()
            .one(&self.db)
            .await
            .map_err(db_err)
    }

    async fn book_lang(&self, novel_id: i64) -> Result<String, AppError> {
        let found = ai_book::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        if let Some(a) = found {
            return Ok(a.source_lang);
        }
        self.original_lang(novel_id).await
    }

    async fn names_lang(&self, novel_id: i64) -> Result<String, AppError> {
        let found = ai_book::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?
            .map(|a| a.source_lang)
            .filter(|l| !l.is_empty() && l != "auto");
        if let Some(lang) = found {
            return Ok(lang);
        }
        self.original_lang(novel_id).await
    }

    async fn entry_by_name(
        &self,
        novel_id: i64,
        name: &str,
    ) -> Result<Option<(WikiEntry, bool)>, AppError> {
        use wiki_entry::Column as C;
        let name = name.trim();
        // why: aliases are a JSON text column; LIKE narrows portably, Rust checks exactly.
        let quoted = serde_json::to_string(name).unwrap_or_default();
        let src = self.names_lang(novel_id).await?;
        let rows: Vec<(String, bool, String, String)> = wiki_entry::Entity::find()
            .select_only()
            .columns([C::Uid, C::Deleted, C::Name, C::Aliases])
            .filter(C::NovelId.eq(novel_id))
            .filter(
                Condition::any()
                    .add(C::Name.eq(name))
                    .add(C::Aliases.like(format!("%{quoted}%"))),
            )
            .filter(
                Condition::any()
                    .add(C::LangSource.eq(""))
                    .add(C::LangSource.eq(src)),
            )
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let named = |r: &(String, bool, String, String)| {
            r.2 == name
                || serde_json::from_str::<Vec<String>>(&r.3)
                    .unwrap_or_default()
                    .iter()
                    .any(|a| a == name)
        };
        let best = rows
            .into_iter()
            .filter(named)
            .min_by_key(|r| (r.1, r.2 != name));
        let Some((uid, removed, _, _)) = best else {
            return Ok(None);
        };
        Ok(self.entry(&uid).await?.map(|(_, e)| (e, removed)))
    }

    async fn is_chapter_title(&self, novel_id: i64, name: &str) -> Result<bool, AppError> {
        use segment::Column as C;
        let text = serde_json::to_string(&[name.trim()]).unwrap_or_default();
        let book = Query::select()
            .column(chapter::Column::Id)
            .from(chapter::Entity)
            .and_where(chapter::Column::NovelId.eq(novel_id))
            .to_owned();
        let found = segment::Entity::find()
            .filter(C::Content.eq(text))
            .filter(C::ChapterId.in_subquery(book))
            .all(&self.db)
            .await
            .map_err(db_err)?;
        for s in found.into_iter().filter(|s| s.position > 0) {
            let before = segment::Entity::find()
                .filter(C::ChapterId.eq(s.chapter_id))
                .filter(C::Lang.eq(s.lang))
                .filter(C::Style.eq(s.style))
                .filter(C::Position.eq(s.position - 1))
                .one(&self.db)
                .await
                .map_err(db_err)?;
            if before.is_some_and(|p| heading_paragraph(&p.content)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn name_holder(
        &self,
        novel_id: i64,
        name: &str,
        uid: &str,
    ) -> Result<Option<(String, bool)>, AppError> {
        wiki_entry::Entity::find()
            .select_only()
            .column(wiki_entry::Column::Uid)
            .column(wiki_entry::Column::Deleted)
            .filter(wiki_entry::Column::NovelId.eq(novel_id))
            .filter(wiki_entry::Column::Name.eq(name))
            .filter(wiki_entry::Column::Uid.ne(uid))
            .into_tuple()
            .one(&self.db)
            .await
            .map_err(db_err)
    }

    async fn skips(&self, novel_id: i64) -> Result<HashSet<String>, AppError> {
        let keys: Vec<String> = wiki_merge_skip::Entity::find()
            .select_only()
            .column(wiki_merge_skip::Column::Uids)
            .filter(wiki_merge_skip::Column::NovelId.eq(novel_id))
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(keys.into_iter().collect())
    }
}

impl WikiEntryStore for SeaOrmWikiRepo {
    async fn remove_entries(&self, uids: &[String], at: i64) -> Result<usize, AppError> {
        let tx = begin_write(&self.db).await?;
        let live: Vec<String> = wiki_entry::Entity::find()
            .select_only()
            .column(wiki_entry::Column::Uid)
            .filter(wiki_entry::Column::Uid.is_in(uids))
            .filter(wiki_entry::Column::Deleted.eq(false))
            .into_tuple()
            .all(&tx)
            .await
            .map_err(db_err)?;
        if live.is_empty() {
            return Ok(0);
        }
        wiki_entry::Entity::update_many()
            .col_expr(wiki_entry::Column::Deleted, Expr::value(true))
            .col_expr(wiki_entry::Column::UpdatedAt, Expr::value(at))
            .filter(wiki_entry::Column::Uid.is_in(&live))
            .exec(&tx)
            .await
            .map_err(db_err)?;
        wiki_relation::Entity::update_many()
            .col_expr(wiki_relation::Column::Deleted, Expr::value(true))
            .col_expr(wiki_relation::Column::UpdatedAt, Expr::value(at))
            .filter(
                Condition::any()
                    .add(wiki_relation::Column::FromUid.is_in(&live))
                    .add(wiki_relation::Column::ToUid.is_in(&live)),
            )
            .exec(&tx)
            .await
            .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;
        Ok(live.len())
    }

    async fn set_aliases(
        &self,
        uid: &str,
        aliases: &[String],
        blocked: &[String],
        at: i64,
    ) -> Result<(), AppError> {
        wiki_entry::Entity::update_many()
            .col_expr(wiki_entry::Column::Aliases, Expr::value(json(aliases)))
            .col_expr(wiki_entry::Column::Blocked, Expr::value(json(blocked)))
            .col_expr(wiki_entry::Column::UpdatedAt, Expr::value(at))
            .filter(wiki_entry::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn set_blocked(&self, uid: &str, blocked: &[String]) -> Result<(), AppError> {
        wiki_entry::Entity::update_many()
            .col_expr(wiki_entry::Column::Blocked, Expr::value(json(blocked)))
            .filter(wiki_entry::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn update_entry(&self, uid: &str, f: &EntryFields, at: i64) -> Result<(), AppError> {
        let mut row = written(f, at);
        row.deleted = Set(false);
        wiki_entry::Entity::update_many()
            .set(row)
            .filter(wiki_entry::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn insert_entry(
        &self,
        novel_id: i64,
        f: &EntryFields,
        first_chapter: Option<i64>,
        at: i64,
    ) -> Result<String, AppError> {
        let uid = new_uid(&self.db).await?;
        let mut row = written(f, at);
        row.uid = Set(uid.clone());
        row.novel_id = Set(novel_id);
        row.summary = Set(String::new());
        row.first_chapter = Set(first_chapter);
        row.deleted = Set(false);
        row.blocked = Set("[]".into());
        row.lang_source = Set(self.names_lang(novel_id).await?);
        wiki_entry::Entity::insert(row)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(uid)
    }

    async fn set_level(
        &self,
        uid: &str,
        rank: i64,
        meta: &WikiMeta,
        at: i64,
    ) -> Result<(), AppError> {
        let meta = serde_json::to_string(meta).unwrap_or_else(|_| "{}".into());
        wiki_entry::Entity::update_many()
            .col_expr(wiki_entry::Column::Rank, Expr::value(rank))
            .col_expr(wiki_entry::Column::Meta, Expr::value(meta))
            .col_expr(wiki_entry::Column::Source, Expr::value("user"))
            .col_expr(wiki_entry::Column::UpdatedAt, Expr::value(at))
            .filter(wiki_entry::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn put_note(&self, note: &WikiNote) -> Result<(), AppError> {
        use wiki_note::Column as C;
        let row = wiki_note::ActiveModel {
            entry_uid: Set(note.entry_uid.clone()),
            lang: Set(note.lang.clone()),
            chapter: Set(note.chapter),
            summary: Set(note.summary.clone()),
        };
        wiki_note::Entity::insert(row)
            .on_conflict(
                OnConflict::columns([C::EntryUid, C::Lang, C::Chapter])
                    .update_column(C::Summary)
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn free_name(&self, uid: &str, at: i64) -> Result<(), AppError> {
        let Some(row) = wiki_entry::Entity::find()
            .filter(wiki_entry::Column::Uid.eq(uid))
            .filter(wiki_entry::Column::Deleted.eq(true))
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(());
        };
        let name = format!("{} #{}", row.name, row.uid);
        let mut row: wiki_entry::ActiveModel = row.into();
        row.name = Set(name);
        row.updated_at = Set(at);
        wiki_entry::Entity::update(row)
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn set_first_chapter(&self, uid: &str, first: Option<i64>) -> Result<(), AppError> {
        wiki_entry::Entity::update_many()
            .col_expr(wiki_entry::Column::FirstChapter, Expr::value(first))
            .filter(wiki_entry::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn set_entry_words(
        &self,
        uid: &str,
        names: &BTreeMap<String, String>,
        summaries: &BTreeMap<String, String>,
        at: Option<i64>,
    ) -> Result<(), AppError> {
        use wiki_entry::Column as C;
        let mut update = wiki_entry::Entity::update_many()
            .col_expr(C::Names, Expr::value(map_json(names)))
            .col_expr(C::Summaries, Expr::value(map_json(summaries)));
        if let Some(at) = at {
            update = update.col_expr(C::UpdatedAt, Expr::value(at));
        }
        update
            .filter(C::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

impl WikiRelationStore for SeaOrmWikiRepo {
    async fn remove_relation(&self, uid: &str, at: i64) -> Result<(), AppError> {
        wiki_relation::Entity::update_many()
            .col_expr(wiki_relation::Column::Deleted, Expr::value(true))
            .col_expr(wiki_relation::Column::UpdatedAt, Expr::value(at))
            .filter(wiki_relation::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn revive_relation(&self, uid: &str, note: &str, at: i64) -> Result<(), AppError> {
        let mut update = wiki_relation::Entity::update_many()
            .col_expr(wiki_relation::Column::Deleted, Expr::value(false))
            .col_expr(wiki_relation::Column::UpdatedAt, Expr::value(at));
        if !note.is_empty() {
            update = update.col_expr(wiki_relation::Column::Note, Expr::value(note));
        }
        update
            .filter(wiki_relation::Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn insert_relation(&self, n: &NewRelation, at: i64) -> Result<String, AppError> {
        let uid = new_uid(&self.db).await?;
        let row = wiki_relation::ActiveModel {
            uid: Set(uid.clone()),
            novel_id: Set(n.novel_id),
            from_uid: Set(n.from_uid.clone()),
            to_uid: Set(n.to_uid.clone()),
            kind: Set(n.kind.clone()),
            note: Set(n.note.clone()),
            first_chapter: Set(n.first_chapter),
            deleted: Set(false),
            updated_at: Set(at),
            labels: Set(serde_json::to_string(&n.labels).unwrap_or_else(|_| "{}".into())),
            embedding: Set(None),
            model: Set(None),
            ..Default::default()
        };
        wiki_relation::Entity::insert(row)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(uid)
    }

    async fn set_relation_labels(
        &self,
        uid: &str,
        labels: &BTreeMap<String, String>,
        at: Option<i64>,
    ) -> Result<(), AppError> {
        use wiki_relation::Column as C;
        let mut update =
            wiki_relation::Entity::update_many().col_expr(C::Labels, Expr::value(map_json(labels)));
        if let Some(at) = at {
            update = update.col_expr(C::UpdatedAt, Expr::value(at));
        }
        update
            .filter(C::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

impl WikiMergeStore for SeaOrmWikiRepo {
    async fn move_relations(&self, from: &str, into: &str, at: i64) -> Result<(), AppError> {
        use wiki_relation::Column as C;
        let tx = begin_write(&self.db).await?;
        let pair = [from, into];
        // Removed rows count too: a link `into` had stays unique.
        let rows = wiki_relation::Entity::find()
            .filter(
                Condition::any()
                    .add(C::FromUid.is_in(pair))
                    .add(C::ToUid.is_in(pair)),
            )
            .all(&tx)
            .await
            .map_err(db_err)?;
        let has = |f: &str, t: &str, k: &str| {
            rows.iter()
                .any(|r| r.from_uid == f && r.to_uid == t && r.kind == k)
        };
        for r in rows.iter().filter(|r| !r.deleted) {
            let between = (r.from_uid == from && r.to_uid == into)
                || (r.from_uid == into && r.to_uid == from);
            let taken = (r.from_uid == from && has(into, &r.to_uid, &r.kind))
                || (r.to_uid == from && has(&r.from_uid, into, &r.kind));
            let mut row = wiki_relation::ActiveModel {
                id: Set(r.id),
                updated_at: Set(at),
                ..Default::default()
            };
            if between || taken {
                row.deleted = Set(true);
            } else if r.from_uid == from {
                row.from_uid = Set(into.into());
            } else if r.to_uid == from {
                row.to_uid = Set(into.into());
            } else {
                continue;
            }
            wiki_relation::Entity::update(row)
                .exec(&tx)
                .await
                .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)
    }

    async fn move_notes(&self, from: &str, into: &str) -> Result<(), AppError> {
        use wiki_note::Column as C;
        let tx = begin_write(&self.db).await?;
        let notes = wiki_note::Entity::find()
            .filter(C::EntryUid.is_in([from, into]))
            .all(&tx)
            .await
            .map_err(db_err)?;
        let taken = |n: &wiki_note::Model| {
            notes
                .iter()
                .any(|o| o.entry_uid == into && o.lang == n.lang && o.chapter == n.chapter)
        };
        for n in notes.iter().filter(|n| n.entry_uid == from && !taken(n)) {
            wiki_note::Entity::update_many()
                .col_expr(C::EntryUid, Expr::value(into))
                .filter(C::EntryUid.eq(from))
                .filter(C::Lang.eq(n.lang.as_str()))
                .filter(C::Chapter.eq(n.chapter))
                .exec(&tx)
                .await
                .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)
    }

    async fn add_skip(&self, novel_id: i64, key: &str, at: i64) -> Result<(), AppError> {
        let row = wiki_merge_skip::ActiveModel {
            novel_id: Set(novel_id),
            uids: Set(key.into()),
            created_at: Set(at),
        };
        wiki_merge_skip::Entity::insert(row)
            .on_conflict_do_nothing()
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

impl WikiBookSettings for SeaOrmWikiRepo {
    async fn set_auto(&self, novel_id: i64, auto: bool) -> Result<(), AppError> {
        let row = wiki_book::ActiveModel {
            novel_id: Set(novel_id),
            auto: Set(auto),
            last_error: Set(None),
        };
        wiki_book::Entity::insert(row)
            .on_conflict(
                OnConflict::column(wiki_book::Column::NovelId)
                    .update_column(wiki_book::Column::Auto)
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn set_error(&self, novel_id: i64, error: Option<&str>) -> Result<(), AppError> {
        let row = wiki_book::ActiveModel {
            novel_id: Set(novel_id),
            auto: Set(true),
            last_error: Set(error.map(str::to_string)),
        };
        wiki_book::Entity::insert(row)
            .on_conflict(
                OnConflict::column(wiki_book::Column::NovelId)
                    .update_column(wiki_book::Column::LastError)
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

impl SeaOrmWikiRepo {
    /// The language a book was imported in; blank for a missing book.
    async fn original_lang(&self, novel_id: i64) -> Result<String, AppError> {
        let book = novel::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(book.map(|n| n.original_lang).unwrap_or_default())
    }

    /// Every relation from `from` to `to`, removed ones too.
    async fn between(&self, from: &str, to: &str) -> Result<Vec<wiki_relation::Model>, AppError> {
        wiki_relation::Entity::find()
            .filter(wiki_relation::Column::FromUid.eq(from))
            .filter(wiki_relation::Column::ToUid.eq(to))
            .all(&self.db)
            .await
            .map_err(db_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{chapter, novel};
    use crate::testing::{
        seed_book, seed_chapters, seed_segment, seed_wiki_entry, seed_wiki_note,
        seed_wiki_relation, test_db, wiki_entry_row,
    };
    use bennovel_core::modules::wiki::{WikiMergeService, WikiRecallService, WikiService};
    use bennovel_core::testing::{FakeChapterFactsRepo, FakeNameIndex, FakeTranslationRewriter};
    use sea_orm::ActiveValue::Set;

    /// Book 1: entries a (ch 1), b (ch 5), c; relations ab, ac; notes on a. Book 2: entry z.
    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_book(&db, 2, "k2").await;
        seed_wiki_entry(&db, 1, "a", "Lin", Some(1)).await;
        seed_wiki_entry(&db, 1, "b", "Mo", Some(5)).await;
        seed_wiki_entry(&db, 1, "c", "Ba", None).await;
        seed_wiki_entry(&db, 2, "z", "Lin", None).await;
        seed_wiki_relation(&db, 1, "ab", "a", "b", Some(1)).await;
        seed_wiki_relation(&db, 1, "ac", "a", "c", Some(3)).await;
        seed_wiki_note(&db, "a", "vi", 1, "young").await;
        seed_wiki_note(&db, "a", "vi", 4, "older").await;
        db
    }

    fn uids<T>(items: &[T], uid: impl Fn(&T) -> &str) -> Vec<String> {
        items.iter().map(|x| uid(x).to_string()).collect()
    }

    #[tokio::test]
    async fn entries_are_the_books_live_ones_by_kind_and_name() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        let all = repo.entries(1).await.unwrap();
        assert_eq!(uids(&all, |e| &e.uid), vec!["c", "a", "b"]);
        assert_eq!(all[1].aliases, vec!["Lin Er"]);
        assert_eq!(all[1].meta.level, "Kim Đan");
    }

    #[tokio::test]
    async fn shows_the_chapter_number_the_book_shows() {
        let db = seeded().await;
        seed_chapters(&db, 1, 1).await;
        chapter::Entity::update_many()
            .col_expr(chapter::Column::NumberMajor, Expr::value(629))
            .col_expr(chapter::Column::NumberMinor, Expr::value(2))
            .exec(&db)
            .await
            .unwrap();
        let repo = SeaOrmWikiRepo::new(db);
        let a = repo.entries(1).await.unwrap().remove(1);
        assert_eq!((a.uid.as_str(), a.first_chapter_shown), ("a", Some(629.2)));
        let ab = repo.relations(1).await.unwrap().remove(0);
        assert_eq!(ab.first_chapter_shown, Some(629.2));
    }

    #[tokio::test]
    async fn removing_entries_hides_them_and_their_relations() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        let n = repo
            .remove_entries(&["b".into(), "z".into(), "nope".into()], 9)
            .await
            .unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            uids(&repo.entries(1).await.unwrap(), |e| &e.uid),
            vec!["c", "a"]
        );
        assert_eq!(
            uids(&repo.relations(1).await.unwrap(), |r| &r.uid),
            vec!["ac"]
        );
        // Already removed: nothing to count.
        assert_eq!(repo.remove_entries(&["b".into()], 10).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn removed_rows_stay_for_sync() {
        let db = seeded().await;
        let repo = SeaOrmWikiRepo::new(db.clone());
        repo.remove_entries(&["a".into()], 9).await.unwrap();
        repo.remove_relation("ab", 9).await.unwrap();
        let ab = wiki_relation::Entity::find()
            .filter(wiki_relation::Column::Uid.eq("ab"))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((ab.deleted, ab.updated_at), (true, 9));
    }

    #[tokio::test]
    async fn state_defaults_to_auto_without_a_row() {
        let db = seeded().await;
        let repo = SeaOrmWikiRepo::new(db.clone());
        assert_eq!(repo.state(1).await.unwrap(), (true, None));
        let row = wiki_book::ActiveModel {
            novel_id: Set(1),
            auto: Set(false),
            last_error: Set(Some("llm-not-set".into())),
        };
        wiki_book::Entity::insert(row)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(
            repo.state(1).await.unwrap(),
            (false, Some("llm-not-set".into()))
        );
    }

    #[tokio::test]
    async fn notes_are_the_books_by_chapter() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        let notes = repo.notes(1).await.unwrap();
        let chapters: Vec<i64> = notes.iter().map(|n| n.chapter).collect();
        assert_eq!(chapters, vec![1, 4]);
        assert!(repo.notes(2).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_service_reads_a_chapter_view_through_sea_orm() {
        let db = seeded().await;
        let service = WikiService::new(
            SeaOrmWikiRepo::new(db.clone()),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let w = service.at_chapter(1, 3).await.unwrap();
        assert_eq!(uids(&w.entries, |e| &e.uid), vec!["c", "a"]);
        assert_eq!(uids(&w.relations, |r| &r.uid), vec!["ac"]);
        assert_eq!(
            w.entries[1].summaries.get("vi").map(String::as_str),
            Some("young")
        );
        // A removed book takes its wiki with it.
        novel::Entity::delete_by_id(1).exec(&db).await.unwrap();
        assert!(service.load(1).await.unwrap().entries.is_empty());
    }

    #[tokio::test]
    async fn entry_reads_removed_ones_with_their_book() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        repo.remove_entries(&["a".into()], 9).await.unwrap();
        let (book, a) = repo.entry("a").await.unwrap().unwrap();
        assert_eq!((book, a.name.as_str()), (1, "Lin"));
        assert_eq!(repo.entry("nope").await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_service_unlinks_and_unblocks_through_sea_orm() {
        let service = WikiService::new(
            SeaOrmWikiRepo::new(seeded().await),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let a = service.unlink("a", "Lin Er").await.unwrap();
        assert!(a.aliases.is_empty());
        assert_eq!(a.blocked, vec!["Lin Er"]);
        service.unblock("a", &["lin er".into()]).await.unwrap();
        let w = service.load(1).await.unwrap();
        assert!(w.entries.iter().all(|e| e.blocked.is_empty()));
    }

    #[tokio::test]
    async fn the_service_adds_and_finds_free_relations_through_sea_orm() {
        let service = WikiService::new(
            SeaOrmWikiRepo::new(seeded().await),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let uid = service
            .add_relation(1, "b", "c", "cứu mạng", "vi", "n")
            .await
            .unwrap();
        assert_eq!(uid.len(), 32);
        let again = service
            .add_relation(1, "b", "c", "cứu mạng", "en", "")
            .await
            .unwrap();
        assert_eq!(uid, again);
        let r = service
            .load(1)
            .await
            .unwrap()
            .relations
            .into_iter()
            .find(|r| r.uid == uid)
            .unwrap();
        assert_eq!(
            (r.note.as_str(), r.labels.get("vi").map(String::as_str)),
            ("n", Some("cứu mạng"))
        );
        // A removed typed relation comes back with a new note.
        service.remove_relation("ab").await.unwrap();
        assert_eq!(
            service
                .add_relation(1, "a", "b", "friend_of", "vi", "x")
                .await
                .unwrap(),
            "ab"
        );
    }

    #[tokio::test]
    async fn the_service_saves_entries_in_the_books_language_through_sea_orm() {
        let db = seeded().await;
        let ai = ai_book::ActiveModel {
            novel_id: Set(1),
            source_lang: Set("zh".into()),
        };
        ai_book::Entity::insert(ai)
            .exec_without_returning(&db)
            .await
            .unwrap();
        let service = WikiService::new(
            SeaOrmWikiRepo::new(db.clone()),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let input = |uid: Option<&str>, name: &str| {
            serde_json::from_value(serde_json::json!({
                "uid": uid, "kind": "level", "name": name, "rank": 2,
                "names": {"vi": "Kim Đan"}, "aliases": ["Jindan"]
            }))
            .unwrap()
        };
        let e = service.save(1, input(None, "金丹")).await.unwrap();
        assert_eq!(
            (e.rank, e.aliases.clone()),
            (Some(2), vec!["Jindan".to_string()])
        );
        let row = wiki_entry::Entity::find()
            .filter(wiki_entry::Column::Uid.eq(&e.uid))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (row.lang_source.as_str(), row.source.as_str()),
            ("zh", "user")
        );
        // Editing the seeded entry "a" keeps its uid and makes it the user's.
        let a = service.save(1, input(Some("a"), "Lin")).await.unwrap();
        assert_eq!((a.uid.as_str(), a.kind.as_str()), ("a", "level"));
    }

    #[tokio::test]
    async fn book_lang_prefers_what_the_ai_found() {
        let db = seeded().await;
        let repo = SeaOrmWikiRepo::new(db.clone());
        assert_eq!(repo.book_lang(1).await.unwrap(), "vi");
        let ai = ai_book::ActiveModel {
            novel_id: Set(1),
            source_lang: Set("ko".into()),
        };
        ai_book::Entity::insert(ai)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(repo.book_lang(1).await.unwrap(), "ko");
        assert_eq!(repo.book_lang(9).await.unwrap(), "");
    }

    #[tokio::test]
    async fn names_lang_skips_an_ai_book_that_said_auto() {
        let db = seeded().await;
        let repo = SeaOrmWikiRepo::new(db.clone());
        let ai = ai_book::ActiveModel {
            novel_id: Set(1),
            source_lang: Set("auto".into()),
        };
        ai_book::Entity::insert(ai)
            .exec_without_returning(&db)
            .await
            .unwrap();
        assert_eq!(repo.book_lang(1).await.unwrap(), "auto");
        assert_eq!(repo.names_lang(1).await.unwrap(), "vi");
        assert_eq!(repo.names_lang(9).await.unwrap(), "");
    }

    #[tokio::test]
    async fn the_service_sets_a_ladder_and_skips_through_sea_orm() {
        let db = seeded().await;
        let service = WikiService::new(
            SeaOrmWikiRepo::new(db.clone()),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        wiki_entry::Entity::update_many()
            .col_expr(wiki_entry::Column::Kind, Expr::value("level"))
            .filter(wiki_entry::Column::Uid.eq("c"))
            .exec(&db)
            .await
            .unwrap();
        assert_eq!(
            service
                .set_ladder(1, "Tu tiên", &["c".into(), "a".into()])
                .await
                .unwrap(),
            1
        );
        let c = service.search(1, "Ba").await.unwrap().remove(0);
        assert_eq!(
            (c.rank, c.meta.system.as_str(), c.source.as_str()),
            (Some(1), "Tu tiên", "user")
        );
        service
            .skip_merge(1, &["b".into(), "a".into()])
            .await
            .unwrap();
        service
            .skip_merge(1, &["a".into(), "b".into()])
            .await
            .unwrap();
        let skips = wiki_merge_skip::Entity::find().all(&db).await.unwrap();
        assert_eq!(skips.len(), 1);
        assert_eq!(skips[0].uids, "a+b");
        let repo = SeaOrmWikiRepo::new(db);
        assert_eq!(
            repo.skips(1).await.unwrap(),
            HashSet::from(["a+b".to_string()])
        );
        assert!(repo.skips(2).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn finds_an_entry_by_name_or_alias_live_first() {
        let db = seeded().await;
        let repo = SeaOrmWikiRepo::new(db.clone());
        repo.set_aliases("b", &["Tiểu Mo".into()], &[], 2)
            .await
            .unwrap();
        let (e, removed) = repo.entry_by_name(1, " Tiểu Mo ").await.unwrap().unwrap();
        assert_eq!((e.uid.as_str(), removed), ("b", false));
        repo.remove_entries(&["a".into()], 2).await.unwrap();
        let (e, removed) = repo.entry_by_name(1, "Lin").await.unwrap().unwrap();
        assert_eq!((e.uid.as_str(), removed), ("a", true));
        let mut other = wiki_entry_row(1, "d", "Kang", None);
        other.lang_source = Set("ko".into());
        wiki_entry::Entity::insert(other)
            .exec_without_returning(&db)
            .await
            .unwrap();
        // An entry of another source language is not this book's "Lin".
        assert_eq!(
            repo.entry_by_name(1, "Lin").await.unwrap().unwrap().0.uid,
            "a"
        );
        assert!(repo.entry_by_name(1, "Tiểu M").await.unwrap().is_none());
    }

    #[tokio::test]
    async fn a_note_per_chapter_is_replaced() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        let note = WikiNote {
            entry_uid: "a".into(),
            lang: "vi".into(),
            chapter: 4,
            summary: "oldest".into(),
        };
        repo.put_note(&note).await.unwrap();
        let notes = repo.notes(1).await.unwrap();
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].summary, "oldest");
    }

    #[tokio::test]
    async fn a_chapter_title_follows_a_heading() {
        let db = seeded().await;
        seed_chapters(&db, 1, 1).await;
        seed_segment(&db, 1, 0, &["Chapter 1"]).await;
        seed_segment(&db, 1, 1, &["Those Who Return"]).await;
        seed_segment(&db, 1, 2, &["Lin"]).await;
        let repo = SeaOrmWikiRepo::new(db);
        assert!(repo.is_chapter_title(1, "Those Who Return").await.unwrap());
        assert!(!repo.is_chapter_title(1, "Lin").await.unwrap());
        assert!(!repo.is_chapter_title(2, "Those Who Return").await.unwrap());
    }

    #[tokio::test]
    async fn the_learning_error_and_switch_are_kept_apart() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        repo.set_error(1, Some("boom")).await.unwrap();
        repo.set_auto(1, false).await.unwrap();
        assert_eq!(repo.state(1).await.unwrap(), (false, Some("boom".into())));
        repo.set_auto(1, true).await.unwrap();
        repo.set_error(1, None).await.unwrap();
        assert_eq!(repo.state(1).await.unwrap(), (true, None));
    }

    #[tokio::test]
    async fn a_new_entry_keeps_its_first_chapter() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        let fields = EntryFields {
            kind: "place".into(),
            name: "Thanh Sơn".into(),
            names: BTreeMap::new(),
            aliases: vec![],
            summaries: BTreeMap::new(),
            rank: None,
            meta: WikiMeta::default(),
            source: "ai".into(),
        };
        let uid = repo.insert_entry(1, &fields, Some(7), 1).await.unwrap();
        let (_, e) = repo.entry(&uid).await.unwrap().unwrap();
        assert_eq!((e.first_chapter, e.source.as_str()), (Some(7), "ai"));
    }

    #[tokio::test]
    async fn writes_words_per_language_keeping_the_time_when_asked() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        let names = BTreeMap::from([("en".to_string(), "Lin".to_string())]);
        let summaries = BTreeMap::from([("en".to_string(), "Hero.".to_string())]);
        repo.set_entry_words("a", &names, &summaries, Some(99))
            .await
            .unwrap();
        let (_, a) = repo.entry("a").await.unwrap().unwrap();
        assert_eq!((a.names, a.summaries, a.updated_at), (names, summaries, 99));
        let labels = BTreeMap::from([("en".to_string(), "godfather".to_string())]);
        repo.set_relation_labels("ab", &labels, None).await.unwrap();
        let ab = repo.relations(1).await.unwrap().remove(0);
        assert_eq!(ab.labels, labels);
    }

    #[tokio::test]
    async fn the_merge_service_moves_relations_and_notes_through_sea_orm() {
        let db = seeded().await;
        seed_wiki_relation(&db, 1, "cb", "c", "b", None).await;
        seed_wiki_note(&db, "b", "vi", 4, "kept").await;
        seed_wiki_note(&db, "b", "vi", 5, "moves").await;
        let service = WikiMergeService::new(
            SeaOrmWikiRepo::new(db.clone()),
            FakeChapterFactsRepo::default(),
            FakeNameIndex::default(),
            FakeTranslationRewriter::default(),
        );
        let kept = service.merge("b", "a", true).await.unwrap();
        assert_eq!(
            (kept.first_chapter, kept.source.as_str()),
            (Some(1), "user")
        );
        let repo = SeaOrmWikiRepo::new(db);
        // a→b links the two and goes; c→b becomes c→a.
        let rels = repo.relations(1).await.unwrap();
        let links: Vec<_> = rels
            .iter()
            .map(|r| (r.from_uid.as_str(), r.to_uid.as_str()))
            .collect();
        assert!(links.contains(&("c", "a")) && links.contains(&("a", "c")));
        assert_eq!(links.len(), 2);
        let notes = repo.notes(1).await.unwrap();
        let of_a: Vec<_> = notes
            .iter()
            .filter(|n| n.entry_uid == "a")
            .map(|n| n.chapter)
            .collect();
        assert_eq!(of_a, vec![1, 4, 5]);
        assert!(repo.entry("b").await.unwrap().is_some());
        assert_eq!(repo.entries(1).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn a_removed_rows_name_can_be_given_up() {
        let repo = SeaOrmWikiRepo::new(seeded().await);
        assert_eq!(
            repo.name_holder(1, "Mo", "a").await.unwrap(),
            Some(("b".into(), false))
        );
        assert_eq!(repo.name_holder(1, "Mo", "b").await.unwrap(), None);
        repo.free_name("b", 9).await.unwrap();
        assert!(repo.name_holder(1, "Mo", "a").await.unwrap().is_some());
        repo.remove_entries(&["b".to_string()], 9).await.unwrap();
        assert_eq!(
            repo.name_holder(1, "Mo", "a").await.unwrap(),
            Some(("b".into(), true))
        );
        repo.free_name("b", 10).await.unwrap();
        assert_eq!(repo.name_holder(1, "Mo", "a").await.unwrap(), None);
        assert_eq!(
            repo.entry_named(1, "Mo #b").await.unwrap(),
            Some("b".into())
        );
    }

    #[tokio::test]
    async fn the_recall_service_reads_the_names_through_sea_orm() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        seed_wiki_entry(&db, 1, "a", "林动", Some(1)).await;
        seed_wiki_entry(&db, 1, "b", "林琅天", Some(1)).await;
        seed_wiki_relation(&db, 1, "r", "b", "a", None).await;
        let s = WikiRecallService::new(SeaOrmWikiRepo::new(db), FakeNameIndex::default());
        let text = "林动 看着 林琅天。";
        let p = s.recall(1, text, "vi").await.unwrap().prompt(text);
        assert!(
            p.contains("- 林动 → Lâm (nhân vật); cảnh giới: Kim Đan #a\n"),
            "{p}"
        );
        assert!(p.contains("Quan hệ:\n"), "{p}");
    }
}
