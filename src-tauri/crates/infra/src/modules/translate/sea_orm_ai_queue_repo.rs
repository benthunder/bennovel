use crate::entities::ai_job::{self, Column as C};
use crate::entities::{chapter, chapter_translation as text, novel, novel_translation, segment};
use crate::{begin_write, db_err};
use bennovel_core::modules::translate::queue_tally::tally;
use bennovel_core::modules::translate::{AiJob, AiQueueRepo, JobRow, QueueProgress};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, Condition, ConnectionTrait, DatabaseConnection, EntityTrait, JoinType,
    PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, RelationTrait,
};
use std::collections::HashSet;

/// `AiQueueRepo` on the library file through SeaORM.
pub struct SeaOrmAiQueueRepo {
    db: DatabaseConnection,
}

impl SeaOrmAiQueueRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

/// Sets `status` (and the error) on the rows `filter` keeps.
async fn set_status(
    db: &impl ConnectionTrait,
    filter: Condition,
    status: &str,
    error: Option<&str>,
) -> Result<usize, AppError> {
    let done = ai_job::Entity::update_many()
        .col_expr(C::Status, Expr::value(status))
        .col_expr(C::Error, Expr::value(error.map(str::to_string)))
        .filter(filter)
        .exec(db)
        .await
        .map_err(db_err)?;
    Ok(done.rows_affected as usize)
}

fn request(novel_id: i64, lang: &str, style: &str) -> Condition {
    Condition::all()
        .add(C::NovelId.eq(novel_id))
        .add(C::Lang.eq(lang))
        .add(C::Style.eq(style))
}

/// The book's chapters from the one at `from_index` on (by number), that have a text
/// of their own and no published AI text in `lang` and `style`.
async fn to_translate(
    db: &impl ConnectionTrait,
    novel_id: i64,
    from_index: usize,
    lang: &str,
    style: &str,
) -> Result<Vec<i64>, AppError> {
    let chapters: Vec<(i64, i64)> = chapter::Entity::find()
        .select_only()
        .columns([chapter::Column::Id, chapter::Column::Number])
        .filter(chapter::Column::NovelId.eq(novel_id))
        .order_by_asc(chapter::Column::Number)
        .into_tuple()
        .all(db)
        .await
        .map_err(db_err)?;
    let Some(&(_, first)) = chapters.get(from_index) else {
        return Ok(Vec::new());
    };
    let ids: Vec<i64> = chapters
        .iter()
        .filter(|(_, n)| *n >= first)
        .map(|(id, _)| *id)
        .collect();
    let own: Vec<(i64, String, Option<String>, String)> = text::Entity::find()
        .select_only()
        .columns([
            text::Column::ChapterId,
            text::Column::Lang,
            text::Column::Style,
            text::Column::Content,
        ])
        .filter(text::Column::ChapterId.is_in(ids.clone()))
        .filter(text::Column::Source.ne("ai"))
        .into_tuple()
        .all(db)
        .await
        .map_err(db_err)?;
    let placed: HashSet<(i64, String, String)> = segment::Entity::find()
        .select_only()
        .columns([
            segment::Column::ChapterId,
            segment::Column::Lang,
            segment::Column::Style,
        ])
        .distinct()
        .filter(segment::Column::ChapterId.is_in(ids.clone()))
        .into_tuple()
        .all(db)
        .await
        .map_err(db_err)?
        .into_iter()
        .collect();
    // why: a row from before segments still keeps its text in `content`.
    let has_text: HashSet<i64> = own
        .into_iter()
        .filter(|(id, l, s, content)| {
            let key = (*id, l.clone(), s.clone().unwrap_or_default());
            let content = content.trim();
            placed.contains(&key) || (!content.is_empty() && content != "[]")
        })
        .map(|(id, ..)| id)
        .collect();
    let published: HashSet<i64> = text::Entity::find()
        .select_only()
        .column(text::Column::ChapterId)
        .filter(text::Column::ChapterId.is_in(ids.clone()))
        .filter(text::Column::Lang.eq(lang))
        .filter(text::Column::Style.eq(style))
        .filter(text::Column::Source.eq("ai"))
        .filter(text::Column::State.eq("published"))
        .into_tuple()
        .all(db)
        .await
        .map_err(db_err)?
        .into_iter()
        .collect();
    Ok(ids
        .into_iter()
        .filter(|id| has_text.contains(id) && !published.contains(id))
        .collect())
}

impl AiQueueRepo for SeaOrmAiQueueRepo {
    async fn enqueue(
        &self,
        novel_id: i64,
        from_index: usize,
        lang: &str,
        style: &str,
        glossary: bool,
        now: i64,
    ) -> Result<usize, AppError> {
        let tx = begin_write(&self.db).await?;
        ai_job::Entity::delete_many()
            .filter(request(novel_id, lang, style).add(C::Status.is_in(["done", "failed"])))
            .exec(&tx)
            .await
            .map_err(db_err)?;
        let paused = request(novel_id, lang, style).add(C::Status.eq("paused"));
        set_status(&tx, paused, "queued", None).await?;
        let mut added = 0;
        for chapter_id in to_translate(&tx, novel_id, from_index, lang, style).await? {
            let row = ai_job::ActiveModel {
                novel_id: Set(novel_id),
                chapter_id: Set(chapter_id),
                lang: Set(lang.into()),
                style: Set(style.into()),
                glossary: Set(glossary),
                status: Set("queued".into()),
                error: Set(None),
                created_at: Set(now),
                ..Default::default()
            };
            let keys = [C::ChapterId, C::Lang, C::Style];
            added += ai_job::Entity::insert(row)
                .on_conflict(OnConflict::columns(keys).do_nothing().to_owned())
                .exec_without_returning(&tx)
                .await
                .map_err(db_err)?;
        }
        tx.commit().await.map_err(db_err)?;
        Ok(added as usize)
    }

    async fn claim(&self) -> Result<Option<AiJob>, AppError> {
        // why: a write transaction, so two workers never take the same chapter.
        let tx = begin_write(&self.db).await?;
        let Some(row) = ai_job::Entity::find()
            .join(JoinType::InnerJoin, ai_job::Relation::Chapter.def())
            .filter(C::Status.eq("queued"))
            .order_by_asc(C::CreatedAt)
            .order_by_asc(chapter::Column::Number)
            .one(&tx)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        set_status(&tx, Condition::all().add(C::Id.eq(row.id)), "running", None).await?;
        tx.commit().await.map_err(db_err)?;
        Ok(Some(AiJob {
            id: row.id,
            novel_id: row.novel_id,
            chapter_id: row.chapter_id,
            lang: row.lang,
            style: row.style,
            glossary: row.glossary,
        }))
    }

    async fn finish(&self, id: i64, error: Option<&str>) -> Result<(), AppError> {
        let status = if error.is_some() { "failed" } else { "done" };
        set_status(&self.db, Condition::all().add(C::Id.eq(id)), status, error).await?;
        Ok(())
    }

    async fn hold(&self, id: i64, error: &str) -> Result<(), AppError> {
        let filter = Condition::any()
            .add(C::Id.eq(id))
            .add(C::Status.eq("queued"));
        set_status(&self.db, filter, "paused", Some(error)).await?;
        Ok(())
    }

    async fn set_paused(&self, id: i64) -> Result<(), AppError> {
        let filter = Condition::all()
            .add(C::Id.eq(id))
            .add(C::Status.eq("running"));
        set_status(&self.db, filter, "paused", None).await?;
        Ok(())
    }

    async fn recover(&self) -> Result<usize, AppError> {
        let held = Condition::all()
            .add(C::Status.eq("paused"))
            .add(C::Error.is_not_null());
        let filter = Condition::any().add(C::Status.eq("running")).add(held);
        set_status(&self.db, filter, "queued", None).await
    }

    async fn requeue(&self, novel_id: i64, states: &[&str]) -> Result<usize, AppError> {
        let filter = Condition::all()
            .add(C::NovelId.eq(novel_id))
            .add(C::Status.is_in(states.iter().copied()));
        set_status(&self.db, filter, "queued", None).await
    }

    async fn pause(&self, novel_id: i64) -> Result<usize, AppError> {
        let filter = Condition::all()
            .add(C::NovelId.eq(novel_id))
            .add(C::Status.eq("queued"));
        set_status(&self.db, filter, "paused", None).await
    }

    async fn remove(&self, novel_id: i64, states: Option<&[&str]>) -> Result<usize, AppError> {
        let mut filter = Condition::all().add(C::NovelId.eq(novel_id));
        if let Some(states) = states {
            filter = filter.add(C::Status.is_in(states.iter().copied()));
        }
        let done = ai_job::Entity::delete_many()
            .filter(filter)
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(done.rows_affected as usize)
    }

    async fn progress(&self, novel_id: Option<i64>) -> Result<Vec<QueueProgress>, AppError> {
        let mut find = ai_job::Entity::find();
        if let Some(id) = novel_id {
            find = find.filter(C::NovelId.eq(id));
        }
        let rows: Vec<JobRow> = find
            .all(&self.db)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(|r| JobRow {
                novel_id: r.novel_id,
                lang: r.lang,
                style: r.style,
                status: r.status,
                error: r.error,
                created_at: r.created_at,
            })
            .collect();
        Ok(tally(&rows, novel_id.is_none()))
    }

    async fn title(&self, novel_id: i64) -> Result<Option<String>, AppError> {
        let Some(book) = novel::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(None);
        };
        Ok(
            novel_translation::Entity::find_by_id((novel_id, book.original_lang))
                .one(&self.db)
                .await
                .map_err(db_err)?
                .map(|t| t.title),
        )
    }

    async fn chapter_index(&self, chapter_id: i64) -> Result<i64, AppError> {
        let Some(me) = chapter::Entity::find_by_id(chapter_id)
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(0);
        };
        let before = chapter::Entity::find()
            .filter(chapter::Column::NovelId.eq(me.novel_id))
            .filter(chapter::Column::Number.lt(me.number))
            .count(&self.db)
            .await
            .map_err(db_err)?;
        Ok(before as i64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapter_text, seed_chapters, seed_segment, test_db};
    use bennovel_core::modules::translate::AiQueueService;

    /// A book of 4 chapters: 1-3 have text, chapter 2 already a published AI text in
    /// vi natural, chapter 4 an empty original.
    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        seed_chapters(&db, 1, 4).await;
        for id in 1..=4 {
            seed_chapter_text(&db, id, "en", None, "published").await;
        }
        for id in 1..=3 {
            seed_segment(&db, id, 0, &["Text."]).await;
        }
        seed_chapter_text(&db, 2, "vi", Some("natural"), "published").await;
        db
    }

    #[tokio::test]
    async fn queues_untranslated_chapters_and_works_through_them() {
        let s = AiQueueService::new(SeaOrmAiQueueRepo::new(seeded().await));
        assert_eq!(s.enqueue(1, 0, "vi", "natural", true).await.unwrap(), 2);
        // Asked again, nothing is added twice.
        assert_eq!(s.enqueue(1, 0, "vi", "natural", true).await.unwrap(), 0);
        let job = s.claim().await.unwrap().unwrap();
        assert_eq!(job.chapter_id, 1);
        s.finish(job.id, Some("bad")).await.unwrap();
        let next = s.claim().await.unwrap().unwrap();
        s.hold(next.id, "no key").await.unwrap();
        let p = &s.progress(1).await.unwrap()[0];
        assert_eq!((p.total, p.failed, p.paused), (2, 1, 1));
        assert_eq!(p.error.as_deref(), Some("no key"));
        assert_eq!(s.recover().await.unwrap(), 1);
        assert_eq!(s.retry(1).await.unwrap(), 1);
        let all = s.progress_all().await.unwrap();
        assert_eq!(
            (all[0].title.as_str(), all[0].progress.queued),
            ("Book 1", 2)
        );
        assert_eq!(s.cancel(1).await.unwrap(), 2);
        assert_eq!(s.clear(1).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn from_a_chapter_on_and_paused_ones_wait() {
        let s = AiQueueService::new(SeaOrmAiQueueRepo::new(seeded().await));
        assert_eq!(s.enqueue(1, 2, "vi", "literal", false).await.unwrap(), 1);
        assert_eq!(s.pause(1).await.unwrap(), 1);
        assert!(s.claim().await.unwrap().is_none());
        assert_eq!(s.resume(1).await.unwrap(), 1);
        let job = s.claim().await.unwrap().unwrap();
        assert_eq!((job.chapter_id, job.glossary), (3, false));
        s.set_paused(job.id).await.unwrap();
        assert_eq!(s.progress(1).await.unwrap()[0].paused, 1);
    }

    #[tokio::test]
    async fn a_chapter_index_is_its_place_in_reading_order() {
        let repo = SeaOrmAiQueueRepo::new(seeded().await);
        assert_eq!(repo.chapter_index(3).await.unwrap(), 2);
        assert_eq!(repo.chapter_index(99).await.unwrap(), 0);
    }
}
