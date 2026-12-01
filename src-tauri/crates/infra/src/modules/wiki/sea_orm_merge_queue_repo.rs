use crate::entities::wiki_merge_block::{self, Column as C};
use crate::{begin_write, db_err};
use bennovel_core::modules::wiki::{MergeAnswer, MergeBlock, MergeQueueRepo, MergeRun};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::Expr;
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect,
};

/// `MergeQueueRepo` on the library file through SeaORM.
pub struct SeaOrmMergeQueueRepo {
    db: DatabaseConnection,
}

impl SeaOrmMergeQueueRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

fn uids_json(uids: &[String]) -> String {
    serde_json::to_string(uids).unwrap_or_default()
}

fn answers_json(answers: &[MergeAnswer]) -> String {
    serde_json::to_string(answers).unwrap_or_default()
}

/// Sets `status` (and clears or sets the error) on the rows `filter` keeps.
async fn set_status(
    db: &impl ConnectionTrait,
    filter: sea_orm::Condition,
    status: &str,
    error: Option<&str>,
) -> Result<usize, AppError> {
    let done = wiki_merge_block::Entity::update_many()
        .col_expr(C::Status, Expr::value(status))
        .col_expr(C::Error, Expr::value(error.map(str::to_string)))
        .filter(filter)
        .exec(db)
        .await
        .map_err(db_err)?;
    Ok(done.rows_affected as usize)
}

/// Inserts `blocks` queued, numbered from `first`.
async fn insert_queued(
    db: &impl ConnectionTrait,
    novel_id: i64,
    first: i64,
    blocks: &[Vec<String>],
    at: i64,
) -> Result<(), AppError> {
    if blocks.is_empty() {
        return Ok(());
    }
    let rows = blocks
        .iter()
        .enumerate()
        .map(|(i, uids)| wiki_merge_block::ActiveModel {
            novel_id: Set(novel_id),
            idx: Set(first + i as i64),
            uids: Set(uids_json(uids)),
            status: Set("queued".into()),
            groups: Set(None),
            error: Set(None),
            created_at: Set(at),
        });
    wiki_merge_block::Entity::insert_many(rows)
        .exec_without_returning(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

fn of_book(novel_id: i64) -> sea_orm::Condition {
    sea_orm::Condition::all().add(C::NovelId.eq(novel_id))
}

impl MergeQueueRepo for SeaOrmMergeQueueRepo {
    async fn left(&self, novel_id: i64) -> Result<i64, AppError> {
        let n = wiki_merge_block::Entity::find()
            .filter(C::NovelId.eq(novel_id))
            .filter(C::Status.ne("done"))
            .count(&self.db)
            .await
            .map_err(db_err)?;
        Ok(n as i64)
    }

    async fn replace(
        &self,
        novel_id: i64,
        blocks: &[Vec<String>],
        at: i64,
    ) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        wiki_merge_block::Entity::delete_many()
            .filter(C::NovelId.eq(novel_id))
            .exec(&tx)
            .await
            .map_err(db_err)?;
        insert_queued(&tx, novel_id, 0, blocks, at).await?;
        tx.commit().await.map_err(db_err)
    }

    async fn add(&self, novel_id: i64, blocks: &[Vec<String>], at: i64) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        let last: Option<i64> = wiki_merge_block::Entity::find()
            .select_only()
            .column_as(C::Idx.max(), "idx")
            .filter(C::NovelId.eq(novel_id))
            .into_tuple::<Option<i64>>()
            .one(&tx)
            .await
            .map_err(db_err)?
            .flatten();
        insert_queued(&tx, novel_id, last.map_or(0, |i| i + 1), blocks, at).await?;
        tx.commit().await.map_err(db_err)
    }

    async fn blocks(&self, novel_id: i64) -> Result<Vec<Vec<String>>, AppError> {
        let rows: Vec<String> = wiki_merge_block::Entity::find()
            .select_only()
            .column(C::Uids)
            .filter(C::NovelId.eq(novel_id))
            .order_by_asc(C::Idx)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .iter()
            .map(|u| serde_json::from_str(u).unwrap_or_default())
            .collect())
    }

    async fn requeue(&self, novel_id: i64, states: &[&str]) -> Result<usize, AppError> {
        let filter = of_book(novel_id).add(C::Status.is_in(states.iter().copied()));
        set_status(&self.db, filter, "queued", None).await
    }

    async fn pause(&self, novel_id: i64) -> Result<usize, AppError> {
        let filter = of_book(novel_id).add(C::Status.eq("queued"));
        set_status(&self.db, filter, "paused", None).await
    }

    async fn clear(&self, novel_id: i64) -> Result<usize, AppError> {
        let done = wiki_merge_block::Entity::delete_many()
            .filter(C::NovelId.eq(novel_id))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(done.rows_affected as usize)
    }

    async fn claim(&self) -> Result<Option<MergeBlock>, AppError> {
        // why: a write transaction, so two workers never take the same block.
        let tx = begin_write(&self.db).await?;
        let Some(row) = wiki_merge_block::Entity::find()
            .filter(C::Status.eq("queued"))
            .order_by_asc(C::CreatedAt)
            .order_by_asc(C::NovelId)
            .order_by_asc(C::Idx)
            .one(&tx)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        let filter = of_book(row.novel_id).add(C::Idx.eq(row.idx));
        set_status(&tx, filter, "running", row.error.as_deref()).await?;
        tx.commit().await.map_err(db_err)?;
        Ok(Some(MergeBlock {
            novel_id: row.novel_id,
            idx: row.idx,
            uids: serde_json::from_str(&row.uids).unwrap_or_default(),
        }))
    }

    async fn finish(
        &self,
        block: &MergeBlock,
        answer: Result<&[MergeAnswer], &str>,
    ) -> Result<(), AppError> {
        let (status, groups, error) = match answer {
            Ok(a) => ("done", Some(answers_json(a)), None),
            Err(e) => ("failed", None, Some(e.to_string())),
        };
        wiki_merge_block::Entity::update_many()
            .col_expr(C::Status, Expr::value(status))
            .col_expr(C::Groups, Expr::value(groups))
            .col_expr(C::Error, Expr::value(error))
            .filter(C::NovelId.eq(block.novel_id))
            .filter(C::Idx.eq(block.idx))
            .filter(C::Status.eq("running"))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn hold(&self, block: &MergeBlock, error: &str) -> Result<(), AppError> {
        let this = sea_orm::Condition::all()
            .add(C::Idx.eq(block.idx))
            .add(C::Status.eq("running"));
        let filter = of_book(block.novel_id).add(
            sea_orm::Condition::any()
                .add(this)
                .add(C::Status.eq("queued")),
        );
        set_status(&self.db, filter, "paused", Some(error)).await?;
        Ok(())
    }

    async fn hold_all(&self, error: &str) -> Result<Vec<i64>, AppError> {
        let books: Vec<i64> = wiki_merge_block::Entity::find()
            .select_only()
            .column(C::NovelId)
            .distinct()
            .filter(C::Status.eq("queued"))
            .order_by_asc(C::NovelId)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let filter = sea_orm::Condition::all().add(C::Status.eq("queued"));
        set_status(&self.db, filter, "paused", Some(error)).await?;
        Ok(books)
    }

    async fn recover(&self) -> Result<usize, AppError> {
        let held = sea_orm::Condition::all()
            .add(C::Status.eq("paused"))
            .add(C::Error.is_not_null());
        let filter = sea_orm::Condition::any()
            .add(C::Status.eq("running"))
            .add(held);
        set_status(&self.db, filter, "queued", None).await
    }

    async fn counts(&self, novel_id: i64) -> Result<MergeRun, AppError> {
        let rows: Vec<(String, Option<String>)> = wiki_merge_block::Entity::find()
            .select_only()
            .column(C::Status)
            .column(C::Error)
            .filter(C::NovelId.eq(novel_id))
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        let n = |s: &str| rows.iter().filter(|(st, _)| st == s).count() as i64;
        let error_of = |s: &str| {
            rows.iter()
                .filter(|(st, _)| st == s)
                .filter_map(|(_, e)| e.clone())
                .max()
        };
        Ok(MergeRun {
            novel_id,
            total: rows.len() as i64,
            done: n("done"),
            failed: n("failed"),
            queued: n("queued"),
            running: n("running"),
            paused: n("paused"),
            error: error_of("paused").or_else(|| error_of("failed")),
            groups: vec![],
        })
    }

    async fn answers(&self, novel_id: i64) -> Result<Vec<(i64, Vec<MergeAnswer>)>, AppError> {
        let rows: Vec<(i64, Option<String>)> = wiki_merge_block::Entity::find()
            .select_only()
            .column(C::Idx)
            .column(C::Groups)
            .filter(C::NovelId.eq(novel_id))
            .filter(C::Status.eq("done"))
            .order_by_asc(C::Idx)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .filter_map(|(idx, g)| Some((idx, serde_json::from_str(&g?).unwrap_or_default())))
            .collect())
    }

    async fn set_answers(
        &self,
        novel_id: i64,
        idx: i64,
        answers: &[MergeAnswer],
    ) -> Result<(), AppError> {
        wiki_merge_block::Entity::update_many()
            .col_expr(C::Groups, Expr::value(answers_json(answers)))
            .filter(C::NovelId.eq(novel_id))
            .filter(C::Idx.eq(idx))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::SeaOrmWikiRepo;
    use crate::testing::{seed_book, seed_wiki_entry, test_db};
    use bennovel_core::modules::wiki::WikiMergeQueueService;
    use bennovel_core::testing::{FakeChapterFactsRepo, FakeChat};
    use std::collections::HashMap;
    use std::sync::Arc;

    async fn repo() -> SeaOrmMergeQueueRepo {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_book(&db, 2, "k2").await;
        SeaOrmMergeQueueRepo::new(db)
    }

    fn answer(uids: &[&str]) -> MergeAnswer {
        MergeAnswer {
            uids: uids.iter().map(|u| u.to_string()).collect(),
            keep: None,
            name: "x".into(),
            raw: String::new(),
            why: String::new(),
        }
    }

    #[tokio::test]
    async fn added_blocks_follow_the_run_and_every_block_is_listed() {
        let q = repo().await;
        q.add(1, &[vec!["a".into(), "b".into()]], 1).await.unwrap();
        q.replace(2, &[vec!["z".into()]], 1).await.unwrap();
        q.add(1, &[vec!["c".into()]], 2).await.unwrap();
        assert_eq!(
            q.blocks(1).await.unwrap(),
            vec![vec!["a".to_string(), "b".into()], vec!["c".to_string()]]
        );
        let first = q.claim().await.unwrap().unwrap();
        q.finish(&first, Ok(&[])).await.unwrap();
        // A done block is still listed, so it is not asked again.
        assert_eq!(q.blocks(1).await.unwrap().len(), 2);
        assert_eq!(q.left(1).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn blocks_are_claimed_in_order_and_kept_with_their_answers() {
        let q = repo().await;
        q.replace(2, &[vec!["z".into()]], 5).await.unwrap();
        q.replace(1, &[vec!["a".into()], vec!["b".into()]], 1)
            .await
            .unwrap();
        assert_eq!(q.left(1).await.unwrap(), 2);
        let first = q.claim().await.unwrap().unwrap();
        assert_eq!(
            (first.novel_id, first.idx, first.uids.clone()),
            (1, 0, vec!["a".to_string()])
        );
        q.finish(&first, Ok(&[answer(&["a", "b"])])).await.unwrap();
        // A block no longer running keeps what it had.
        q.finish(&first, Err("late")).await.unwrap();
        let second = q.claim().await.unwrap().unwrap();
        q.finish(&second, Err("bad answer")).await.unwrap();
        let run = q.counts(1).await.unwrap();
        assert_eq!((run.total, run.done, run.failed), (2, 1, 1));
        assert_eq!(run.error.as_deref(), Some("bad answer"));
        assert_eq!(
            q.answers(1).await.unwrap(),
            vec![(0, vec![answer(&["a", "b"])])]
        );
        q.set_answers(1, 0, &[]).await.unwrap();
        assert_eq!(q.answers(1).await.unwrap(), vec![(0, vec![])]);
        assert_eq!(q.requeue(1, &["failed"]).await.unwrap(), 1);
        assert_eq!(q.claim().await.unwrap().unwrap().idx, 1);
        assert_eq!(q.claim().await.unwrap().unwrap().novel_id, 2);
        assert!(q.claim().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn held_blocks_wait_and_come_back_on_recover_but_paused_ones_do_not() {
        let q = repo().await;
        q.replace(
            1,
            &[vec!["a".into()], vec!["b".into()], vec!["c".into()]],
            1,
        )
        .await
        .unwrap();
        let b = q.claim().await.unwrap().unwrap();
        q.hold(&b, "llm-network: down").await.unwrap();
        let run = q.counts(1).await.unwrap();
        assert_eq!(
            (run.paused, run.error.as_deref()),
            (3, Some("llm-network: down"))
        );
        assert_eq!(q.recover().await.unwrap(), 3);
        assert_eq!(q.pause(1).await.unwrap(), 3);
        assert_eq!(q.recover().await.unwrap(), 0);
        assert_eq!(q.requeue(1, &["paused"]).await.unwrap(), 3);
        assert_eq!(q.hold_all("llm-not-set").await.unwrap(), vec![1]);
        assert_eq!(q.clear(1).await.unwrap(), 3);
        assert_eq!(q.counts(1).await.unwrap().total, 0);
    }

    #[tokio::test]
    async fn the_queue_service_runs_through_sea_orm() {
        let q = repo().await;
        let db = q.db.clone();
        seed_wiki_entry(&db, 1, "a", "Lin", None).await;
        seed_wiki_entry(&db, 1, "b", "Lin Dong", None).await;
        let s =
            WikiMergeQueueService::new(SeaOrmWikiRepo::new(db), FakeChapterFactsRepo::default(), q)
                .with_waits(vec![]);
        let run = s.start(1, false).await.unwrap();
        assert!(run.queued >= 1);
        let reply = r#"{"groups":[{"ids":[1,2],"keep":1,"name":"Lâm Động","why":"một"}]}"#;
        let llm = Arc::new(FakeChat::new(vec![reply.into(); 4]));
        let mut books = HashMap::new();
        while s
            .work_next(llm.clone(), &mut books)
            .await
            .unwrap()
            .is_some()
        {}
        let run = s.status(1).await.unwrap();
        assert_eq!(run.done, run.total);
        assert_eq!(run.groups.len(), 1, "{run:?}");
        assert_eq!(
            s.drop_applied(1, &[vec!["a".into(), "b".into()]])
                .await
                .unwrap(),
            1
        );
    }
}
