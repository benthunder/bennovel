use crate::db_err;
use crate::entities::ai_part;
use bennovel_core::modules::translate::{ChapterVersion, PartCacheRepo};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::OnConflict;
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

/// `PartCacheRepo` on the library file through SeaORM.
pub struct SeaOrmPartCacheRepo {
    db: DatabaseConnection,
}

impl SeaOrmPartCacheRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

fn id(at: &ChapterVersion, part: &str) -> (i64, String, String, String) {
    (
        at.chapter_id,
        at.lang.clone(),
        at.style.clone(),
        part.to_string(),
    )
}

impl PartCacheRepo for SeaOrmPartCacheRepo {
    async fn part(&self, at: &ChapterVersion, part: &str) -> Result<Option<String>, AppError> {
        let row = ai_part::Entity::find_by_id(id(at, part))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|r| r.reply))
    }

    async fn put_part(
        &self,
        at: &ChapterVersion,
        part: &str,
        reply: &str,
        now: i64,
    ) -> Result<(), AppError> {
        let row = ai_part::ActiveModel {
            chapter_id: Set(at.chapter_id),
            lang: Set(at.lang.clone()),
            style: Set(at.style.clone()),
            part: Set(part.to_string()),
            reply: Set(reply.to_string()),
            created_at: Set(now),
        };
        let upsert = OnConflict::columns([
            ai_part::Column::ChapterId,
            ai_part::Column::Lang,
            ai_part::Column::Style,
            ai_part::Column::Part,
        ])
        .update_column(ai_part::Column::Reply)
        .to_owned();
        ai_part::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn clear_parts(&self, at: &ChapterVersion) -> Result<(), AppError> {
        ai_part::Entity::delete_many()
            .filter(ai_part::Column::ChapterId.eq(at.chapter_id))
            .filter(ai_part::Column::Lang.eq(&at.lang))
            .filter(ai_part::Column::Style.eq(&at.style))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn keeps_replaces_and_clears_a_chapters_parts() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        let repo = SeaOrmPartCacheRepo::new(db);
        let at = ChapterVersion {
            chapter_id: 1,
            lang: "vi".into(),
            style: "natural".into(),
        };
        repo.put_part(&at, "a", "1", 0).await.unwrap();
        repo.put_part(&at, "a", "2", 0).await.unwrap();
        assert_eq!(repo.part(&at, "a").await.unwrap().as_deref(), Some("2"));
        let other = ChapterVersion {
            style: "literal".into(),
            ..at.clone()
        };
        assert_eq!(repo.part(&other, "a").await.unwrap(), None);
        repo.clear_parts(&at).await.unwrap();
        assert_eq!(repo.part(&at, "a").await.unwrap(), None);
    }
}
