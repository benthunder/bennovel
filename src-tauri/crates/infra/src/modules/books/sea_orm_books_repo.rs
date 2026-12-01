use super::book_row::BookRow;
use crate::entities::{
    author, chapter, chapter_image, novel, novel_translation, reading_history, rule_list, tombstone,
};
use crate::{begin_write, db_err};
use bennovel_core::modules::books::{BookEdit, BooksRepo, LibraryBook};
use bennovel_core::shared::{unique_slug, AppError};
use sea_orm::sea_query::{Expr, ExprTrait, Func, OnConflict, Query};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, JoinType, QueryFilter,
    QueryOrder, QuerySelect, RelationTrait, Select,
};

/// Key of a book's cover in `chapter_images` (not a path any book uses).
pub(super) const COVER_KEY: &str = ":cover";
const UNKNOWN_SLUG: &str = "unknown";

/// `BooksRepo` on the library file through SeaORM.
pub struct SeaOrmBooksRepo {
    db: DatabaseConnection,
}

impl SeaOrmBooksRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Novels with their original-language title, author, history and whether a cover exists.
    fn select() -> Select<novel::Entity> {
        let cover = Query::select()
            .expr(Expr::val(1))
            .from(chapter_image::Entity)
            .and_where(
                Expr::col((chapter_image::Entity, chapter_image::Column::NovelId))
                    .equals((novel::Entity, novel::Column::Id)),
            )
            .and_where(Expr::col((chapter_image::Entity, chapter_image::Column::Key)).eq(COVER_KEY))
            .to_owned();
        novel::Entity::find()
            .select_only()
            .column_as(novel::Column::Id, "novel_id")
            .column_as(novel_translation::Column::Title, "title")
            .column_as(novel::Column::OriginalLang, "lang")
            .column_as(novel::Column::SourceFormat, "format")
            .column_as(novel::Column::SourceName, "source_name")
            .column_as(novel::Column::ChapterCount, "chapter_count")
            .column_as(novel::Column::CreatedAt, "created_at")
            .column_as(reading_history::Column::ChapterNumber, "chapter_number")
            .column_as(reading_history::Column::Progress, "progress")
            .column_as(reading_history::Column::LastReadAt, "last_read_at")
            .column_as(author::Column::Slug, "author_slug")
            .column_as(author::Column::Name, "author_name")
            .column_as(novel_translation::Column::Description, "description")
            .expr_as(Expr::exists(cover), "has_cover")
            .join(
                JoinType::InnerJoin,
                novel::Relation::Translation.def().on_condition(|n, t| {
                    Expr::col((t, novel_translation::Column::Lang))
                        .equals((n, novel::Column::OriginalLang))
                        .into()
                }),
            )
            .join(JoinType::InnerJoin, novel::Relation::Author.def())
            .join(JoinType::LeftJoin, novel::Relation::History.def())
    }

    /// The id of author `name` (the shared "Unknown" row when None), added if new.
    pub(super) async fn author_id(
        db: &impl ConnectionTrait,
        name: Option<&str>,
    ) -> Result<i64, AppError> {
        let (slug, name, found) = match name {
            None => (
                UNKNOWN_SLUG.to_string(),
                "Unknown",
                author::Column::Slug.eq(UNKNOWN_SLUG),
            ),
            Some(name) => (
                unique_slug(name),
                name,
                author::Column::Name
                    .eq(name)
                    .and(author::Column::Slug.ne(UNKNOWN_SLUG)),
            ),
        };
        let existing = author::Entity::find()
            .filter(found)
            .order_by_asc(author::Column::Id)
            .one(db)
            .await
            .map_err(db_err)?;
        if let Some(a) = existing {
            return Ok(a.id);
        }
        let row = author::ActiveModel {
            slug: Set(slug),
            name: Set(name.to_string()),
            created_at: Set(bennovel_core::shared::now_iso()),
            ..Default::default()
        };
        let res = author::Entity::insert(row).exec(db).await.map_err(db_err)?;
        Ok(res.last_insert_id)
    }

    async fn drop_unused_authors(db: &impl ConnectionTrait) -> Result<(), AppError> {
        let used = Query::select()
            .column(novel::Column::AuthorId)
            .from(novel::Entity)
            .to_owned();
        author::Entity::delete_many()
            .filter(author::Column::Id.not_in_subquery(used))
            .exec(db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn book_key(
        db: &impl ConnectionTrait,
        novel_id: i64,
    ) -> Result<Option<String>, AppError> {
        let key: Option<Option<String>> = novel::Entity::find_by_id(novel_id)
            .select_only()
            .column(novel::Column::BookKey)
            .into_tuple()
            .one(db)
            .await
            .map_err(db_err)?;
        Ok(key.flatten())
    }
}

impl BooksRepo for SeaOrmBooksRepo {
    async fn list(&self) -> Result<Vec<LibraryBook>, AppError> {
        let read_or_added = Func::coalesce([
            Expr::col((reading_history::Entity, reading_history::Column::LastReadAt)),
            Expr::col((novel::Entity, novel::Column::CreatedAt)),
        ]);
        let rows = Self::select()
            .order_by_desc(read_or_added)
            .order_by_desc(novel::Column::Id)
            .into_model::<BookRow>()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(LibraryBook::from).collect())
    }

    async fn get(&self, novel_id: i64) -> Result<Option<LibraryBook>, AppError> {
        let row = Self::select()
            .filter(novel::Column::Id.eq(novel_id))
            .into_model::<BookRow>()
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(LibraryBook::from))
    }

    async fn save_progress(
        &self,
        novel_id: i64,
        number: i64,
        progress: f64,
        at: &str,
    ) -> Result<(), AppError> {
        let found: Option<(i64, String)> = chapter::Entity::find()
            .select_only()
            .column(chapter::Column::Id)
            .column(novel::Column::OriginalLang)
            .join(JoinType::InnerJoin, chapter::Relation::Novel.def())
            .filter(chapter::Column::NovelId.eq(novel_id))
            .filter(chapter::Column::Number.eq(number))
            .into_tuple()
            .one(&self.db)
            .await
            .map_err(db_err)?;
        let Some((chapter_id, lang)) = found else {
            return Ok(());
        };
        let row = reading_history::ActiveModel {
            novel_id: Set(novel_id),
            chapter_id: Set(chapter_id),
            chapter_number: Set(number),
            lang: Set(lang),
            progress: Set(progress),
            last_read_at: Set(at.to_string()),
        };
        let upsert = OnConflict::column(reading_history::Column::NovelId)
            .update_columns([
                reading_history::Column::ChapterId,
                reading_history::Column::ChapterNumber,
                reading_history::Column::Lang,
                reading_history::Column::Progress,
                reading_history::Column::LastReadAt,
            ])
            .to_owned();
        reading_history::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn update_details(
        &self,
        novel_id: i64,
        edit: &BookEdit,
        at: &str,
    ) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        let author_id = Self::author_id(&tx, edit.author.as_deref()).await?;
        novel::Entity::update_many()
            .col_expr(novel::Column::AuthorId, Expr::value(author_id))
            .col_expr(novel::Column::UpdatedAt, Expr::value(at))
            .filter(novel::Column::Id.eq(novel_id))
            .exec(&tx)
            .await
            .map_err(db_err)?;
        let lang = Query::select()
            .column(novel::Column::OriginalLang)
            .from(novel::Entity)
            .and_where(novel::Column::Id.eq(novel_id))
            .to_owned();
        let mut details = novel_translation::Entity::update_many()
            .col_expr(
                novel_translation::Column::Description,
                Expr::value(edit.description.clone()),
            )
            .filter(novel_translation::Column::NovelId.eq(novel_id))
            .filter(novel_translation::Column::Lang.in_subquery(lang));
        if let Some(title) = &edit.title {
            details = details
                .col_expr(novel_translation::Column::Title, Expr::value(title.clone()))
                .col_expr(novel_translation::Column::UpdatedAt, Expr::value(at));
        }
        details.exec(&tx).await.map_err(db_err)?;
        Self::drop_unused_authors(&tx).await?;
        tx.commit().await.map_err(db_err)
    }

    async fn delete(&self, novel_id: i64, deleted_at: i64) -> Result<(), AppError> {
        let tx = begin_write(&self.db).await?;
        if let Some(key) = Self::book_key(&tx, novel_id).await? {
            let stone = tombstone::ActiveModel {
                kind: Set("book".into()),
                key: Set(key.clone()),
                deleted_at: Set(deleted_at),
            };
            tombstone::Entity::insert(stone)
                .on_conflict(
                    OnConflict::columns([tombstone::Column::Kind, tombstone::Column::Key])
                        .update_column(tombstone::Column::DeletedAt)
                        .to_owned(),
                )
                .exec_without_returning(&tx)
                .await
                .map_err(db_err)?;
            rule_list::Entity::delete_many()
                .filter(rule_list::Column::Scope.eq("book"))
                .filter(rule_list::Column::Key.eq(key))
                .exec(&tx)
                .await
                .map_err(db_err)?;
        }
        novel::Entity::delete_by_id(novel_id)
            .exec(&tx)
            .await
            .map_err(db_err)?;
        Self::drop_unused_authors(&tx).await?;
        tx.commit().await.map_err(db_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};
    use bennovel_core::modules::books::BooksService;
    use bennovel_core::testing::FakeOriginalFiles;

    async fn repo() -> SeaOrmBooksRepo {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 3).await;
        seed_book(&db, 2, "k2").await;
        SeaOrmBooksRepo::new(db)
    }

    #[tokio::test]
    async fn lists_the_most_recently_read_first() {
        let repo = repo().await;
        let ids = |books: Vec<LibraryBook>| books.iter().map(|b| b.novel_id).collect::<Vec<_>>();
        assert_eq!(ids(repo.list().await.unwrap()), vec![2, 1]);
        repo.save_progress(1, 2, 0.5, "2026-06-01T00:00:00.000Z")
            .await
            .unwrap();
        assert_eq!(ids(repo.list().await.unwrap()), vec![1, 2]);
    }

    #[tokio::test]
    async fn get_maps_title_author_and_history() {
        let repo = repo().await;
        repo.save_progress(1, 3, 0.25, "t").await.unwrap();
        let book = repo.get(1).await.unwrap().unwrap();
        assert_eq!(book.title, "Book 1");
        assert_eq!(book.author.as_deref(), Some("A"));
        assert_eq!(book.chapter_count, 3);
        let last = book.last_read.unwrap();
        assert_eq!((last.index, last.progress), (2, 0.25));
        assert_eq!(repo.get(9).await.unwrap(), None);
    }

    #[tokio::test]
    async fn progress_on_a_missing_chapter_is_ignored() {
        let repo = repo().await;
        repo.save_progress(1, 99, 0.5, "t").await.unwrap();
        assert_eq!(repo.get(1).await.unwrap().unwrap().last_read, None);
    }

    #[tokio::test]
    async fn sees_a_cover_picture() {
        let repo = repo().await;
        let cover = chapter_image::ActiveModel {
            novel_id: Set(1),
            key: Set(COVER_KEY.into()),
            mime: Set("image/png".into()),
            data: Set(vec![1]),
        };
        chapter_image::Entity::insert(cover)
            .exec_without_returning(&repo.db)
            .await
            .unwrap();
        assert!(repo.get(1).await.unwrap().unwrap().has_cover);
        assert!(!repo.get(2).await.unwrap().unwrap().has_cover);
    }

    #[tokio::test]
    async fn update_changes_details_and_drops_unused_authors() {
        let repo = repo().await;
        let edit = BookEdit::from_input("New", "", "about");
        repo.update_details(1, &edit, "t").await.unwrap();
        let book = repo.get(1).await.unwrap().unwrap();
        assert_eq!(
            (book.title.as_str(), book.description.as_str()),
            ("New", "about")
        );
        assert_eq!(book.author, None);
        // Book 2 still uses author A.
        assert_eq!(author::Entity::find().all(&repo.db).await.unwrap().len(), 2);
        repo.update_details(2, &edit, "t").await.unwrap();
        let names: Vec<String> = author::Entity::find()
            .all(&repo.db)
            .await
            .unwrap()
            .into_iter()
            .map(|a| a.name)
            .collect();
        assert_eq!(names, vec!["Unknown"]);
    }

    #[tokio::test]
    async fn update_reuses_an_author_with_the_same_name() {
        let repo = repo().await;
        repo.update_details(2, &BookEdit::from_input("", "A", ""), "t")
            .await
            .unwrap();
        assert_eq!(author::Entity::find().all(&repo.db).await.unwrap().len(), 1);
        assert_eq!(repo.get(2).await.unwrap().unwrap().title, "Book 2");
    }

    #[tokio::test]
    async fn delete_leaves_a_tombstone_and_drops_the_rule_lists() {
        let repo = repo().await;
        let rules = rule_list::ActiveModel {
            scope: Set("book".into()),
            key: Set("k1".into()),
            lang: Set("vi".into()),
            rules: Set("[]".into()),
            updated_at: Set(0),
        };
        rule_list::Entity::insert(rules)
            .exec_without_returning(&repo.db)
            .await
            .unwrap();
        repo.delete(1, 42).await.unwrap();
        assert_eq!(repo.get(1).await.unwrap(), None);
        assert!(rule_list::Entity::find()
            .all(&repo.db)
            .await
            .unwrap()
            .is_empty());
        let stone = tombstone::Entity::find()
            .one(&repo.db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((stone.key.as_str(), stone.deleted_at), ("k1", 42));
        assert!(chapter::Entity::find()
            .all(&repo.db)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn the_service_runs_through_sea_orm() {
        let service = BooksService::new(repo().await, FakeOriginalFiles::default());
        service.save_progress(1, 0, 2.0).await.unwrap();
        let book = service.find(1).await.unwrap();
        assert_eq!(book.last_read.unwrap().progress, 1.0);
        service.delete(2).await.unwrap();
        assert_eq!(service.list().await.unwrap().len(), 1);
    }
}
