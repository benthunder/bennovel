use super::chapter_shown::chapter_shown;
use super::wiki_entry_row::WikiEntryRow;
use super::wiki_relation_row::WikiRelationRow;
use crate::entities::{wiki_book, wiki_entry, wiki_note, wiki_relation};
use crate::{begin_write, db_err};
use bennovel_core::modules::wiki::{WikiEntry, WikiNote, WikiRelation, WikiRepo};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{Expr, Query, SelectStatement};
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
};

/// `WikiRepo` on the library file through SeaORM.
pub struct SeaOrmWikiRepo {
    db: DatabaseConnection,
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

impl WikiRepo for SeaOrmWikiRepo {
    async fn entries(&self, novel_id: i64) -> Result<Vec<WikiEntry>, AppError> {
        use wiki_entry::Column as C;
        let rows = wiki_entry::Entity::find()
            .select_only()
            .columns([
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{chapter, novel};
    use crate::testing::{
        seed_book, seed_chapters, seed_wiki_entry, seed_wiki_note, seed_wiki_relation, test_db,
    };
    use bennovel_core::modules::wiki::WikiService;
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
            .col_expr(chapter::Column::DisplayNumber, Expr::value(629.0))
            .exec(&db)
            .await
            .unwrap();
        let repo = SeaOrmWikiRepo::new(db);
        let a = repo.entries(1).await.unwrap().remove(1);
        assert_eq!((a.uid.as_str(), a.first_chapter_shown), ("a", Some(629.0)));
        let ab = repo.relations(1).await.unwrap().remove(0);
        assert_eq!(ab.first_chapter_shown, Some(629.0));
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
        let service = WikiService::new(SeaOrmWikiRepo::new(db.clone()));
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
}
