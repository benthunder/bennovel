use crate::db_err;
use crate::entities::{chapter, chapter_wiki_fact, wiki_chapter};
use bennovel_core::modules::wiki::{ChapterFactsRepo, KeptFacts};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{OnConflict, Query, SelectStatement};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect};

/// `ChapterFactsRepo` on the library file through SeaORM.
pub struct SeaOrmChapterFactsRepo {
    db: DatabaseConnection,
}

impl SeaOrmChapterFactsRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

/// Chapters the wiki has read, as a subquery.
fn learnt() -> SelectStatement {
    Query::select()
        .column(wiki_chapter::Column::ChapterId)
        .from(wiki_chapter::Entity)
        .to_owned()
}

impl ChapterFactsRepo for SeaOrmChapterFactsRepo {
    async fn pending_books(&self) -> Result<Vec<i64>, AppError> {
        let unread = Query::select()
            .column(chapter_wiki_fact::Column::ChapterId)
            .from(chapter_wiki_fact::Entity)
            .and_where(chapter_wiki_fact::Column::ChapterId.not_in_subquery(learnt()))
            .to_owned();
        chapter::Entity::find()
            .select_only()
            .column(chapter::Column::NovelId)
            .distinct()
            .filter(chapter::Column::Id.in_subquery(unread))
            .order_by_asc(chapter::Column::NovelId)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)
    }

    async fn kept(&self, novel_id: i64) -> Result<Vec<KeptFacts>, AppError> {
        use chapter_wiki_fact::Column as C;
        let rows = chapter_wiki_fact::Entity::find()
            .inner_join(chapter::Entity)
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(C::ChapterId.not_in_subquery(learnt()))
            .order_by_asc(chapter::Column::Number)
            .order_by_desc(C::CreatedAt)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|f| KeptFacts {
                chapter_id: f.chapter_id,
                lang: f.lang,
                found: serde_json::from_str(&f.facts).unwrap_or_default(),
            })
            .collect())
    }

    async fn facts_in(
        &self,
        novel_id: i64,
        lang: &str,
    ) -> Result<Vec<(i64, Vec<String>)>, AppError> {
        use chapter_wiki_fact::Column as C;
        let rows: Vec<(i64, String)> = chapter_wiki_fact::Entity::find()
            .select_only()
            .column(chapter::Column::Number)
            .column(C::Facts)
            .inner_join(chapter::Entity)
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(C::Lang.eq(lang))
            .order_by_asc(chapter::Column::Number)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|(n, facts)| (n, serde_json::from_str(&facts).unwrap_or_default()))
            .collect())
    }

    async fn keep(
        &self,
        chapter_id: i64,
        lang: &str,
        found: &[String],
        at: i64,
    ) -> Result<(), AppError> {
        let row = chapter_wiki_fact::ActiveModel {
            chapter_id: Set(chapter_id),
            lang: Set(lang.into()),
            facts: Set(serde_json::to_string(found).unwrap_or_else(|_| "[]".into())),
            created_at: Set(at),
        };
        let replace = OnConflict::columns([
            chapter_wiki_fact::Column::ChapterId,
            chapter_wiki_fact::Column::Lang,
        ])
        .update_columns([
            chapter_wiki_fact::Column::Facts,
            chapter_wiki_fact::Column::CreatedAt,
        ])
        .to_owned();
        chapter_wiki_fact::Entity::insert(row)
            .on_conflict(replace)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn learnt(&self, chapter_id: i64) -> Result<bool, AppError> {
        let row = wiki_chapter::Entity::find_by_id(chapter_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.is_some())
    }

    async fn mark_learnt(&self, chapter_id: i64, at: i64) -> Result<(), AppError> {
        let row = wiki_chapter::ActiveModel {
            chapter_id: Set(chapter_id),
            done_at: Set(at),
        };
        wiki_chapter::Entity::insert(row)
            .on_conflict(
                OnConflict::column(wiki_chapter::Column::ChapterId)
                    .update_column(wiki_chapter::Column::DoneAt)
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn chapter_number(&self, chapter_id: i64) -> Result<Option<i64>, AppError> {
        let row = chapter::Entity::find_by_id(chapter_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|c| c.number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::wiki::SeaOrmWikiRepo;
    use crate::testing::{seed_book, seed_chapters, test_db};
    use bennovel_core::modules::wiki::WikiLearnService;
    use bennovel_core::modules::wiki::WikiReader;

    async fn keep(db: &DatabaseConnection, chapter_id: i64, lang: &str, found: &[&str], at: i64) {
        let found: Vec<String> = found.iter().map(|f| f.to_string()).collect();
        SeaOrmChapterFactsRepo::new(db.clone())
            .keep(chapter_id, lang, &found, at)
            .await
            .unwrap();
    }

    async fn seeded() -> DatabaseConnection {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 3).await;
        db
    }

    #[tokio::test]
    async fn kept_facts_come_in_reading_order_until_learnt() {
        let db = seeded().await;
        keep(&db, 2, "vi", &["b"], 1).await;
        keep(&db, 1, "en", &["a-old"], 1).await;
        keep(&db, 1, "vi", &["a-new"], 2).await;
        let repo = SeaOrmChapterFactsRepo::new(db);
        assert_eq!(repo.pending_books().await.unwrap(), vec![1]);
        let kept = repo.kept(1).await.unwrap();
        let order: Vec<_> = kept.iter().map(|k| k.found[0].as_str()).collect();
        assert_eq!(order, vec!["a-new", "a-old", "b"]);
        let vi = repo.facts_in(1, "vi").await.unwrap();
        assert_eq!(
            vi,
            vec![(1, vec!["a-new".to_string()]), (2, vec!["b".to_string()])]
        );
        // Kept again, a chapter's facts replace the old ones.
        repo.keep(2, "vi", &["c".to_string()], 3).await.unwrap();
        assert_eq!(
            repo.facts_in(1, "vi").await.unwrap()[1].1,
            vec!["c".to_string()]
        );
        repo.mark_learnt(1, 5).await.unwrap();
        repo.mark_learnt(2, 5).await.unwrap();
        assert!(repo.learnt(2).await.unwrap());
        assert!(repo.pending_books().await.unwrap().is_empty());
        assert_eq!(repo.chapter_number(3).await.unwrap(), Some(3));
    }

    #[tokio::test]
    async fn the_learn_service_fills_the_wiki_through_sea_orm() {
        let db = seeded().await;
        let facts = [
            r#"{"entries":[{"name":"Lin","kind":"character","translated":"Lâm","summary":"Kiếm khách."},{"name":"Mo","kind":"character"}],"relations":[{"from":"Lin","to":"Mo","relation":"friend_of"}]}"#,
        ];
        keep(&db, 2, "vi", &facts, 1).await;
        let service = WikiLearnService::new(
            SeaOrmWikiRepo::new(db.clone()),
            SeaOrmChapterFactsRepo::new(db.clone()),
        );
        assert_eq!(service.learn_pending().await.unwrap(), vec![(1, 3)]);
        let repo = SeaOrmWikiRepo::new(db);
        let lin = repo.entry_by_name(1, "Lin").await.unwrap().unwrap().0;
        assert_eq!(
            (lin.first_chapter, lin.names["vi"].as_str()),
            (Some(2), "Lâm")
        );
        assert_eq!(repo.relations(1).await.unwrap().len(), 1);
        assert_eq!(repo.notes(1).await.unwrap()[0].chapter, 2);
        assert_eq!(repo.state(1).await.unwrap(), (true, None));
    }
}
