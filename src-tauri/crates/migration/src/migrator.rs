use super::{DataStep, SqlStep, LEGACY_NAMES, LEGACY_SQL};
use sea_orm_migration::prelude::*;

/// The step (1-based) after which `content` holds blocks.
const BLOCKS_VERSION: usize = 18;
/// The step (1-based) that moves `content` into table `segments`.
const SEGMENTS_VERSION: usize = 19;

/// Every migration of the library file, oldest first.
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        LEGACY_NAMES
            .iter()
            .zip(LEGACY_SQL)
            .enumerate()
            .map(|(i, (name, sql))| {
                let data = match i + 1 {
                    BLOCKS_VERSION => Some(DataStep::Blocks),
                    SEGMENTS_VERSION => Some(DataStep::Segments),
                    _ => None,
                };
                Box::new(SqlStep { name, sql, data }) as Box<dyn MigrationTrait>
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm_migration::sea_orm::{ConnectionTrait, Database, Statement};

    #[tokio::test]
    async fn builds_the_whole_schema_on_a_new_file() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        Migrator::up(&db, None).await.unwrap();
        let row = db
            .query_one_raw(Statement::from_string(
                db.get_database_backend(),
                "select count(*) from sqlite_master where type = 'table' and name in
                 ('novels', 'chapters', 'segments', 'wiki_entries', 'ai_jobs', 'sync_state')",
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(row.try_get_by_index::<i64>(0).unwrap(), 6);
        assert_eq!(
            Migrator::get_pending_migrations(&db).await.unwrap().len(),
            0
        );
    }

    #[tokio::test]
    async fn shown_chapter_numbers_become_major_and_minor() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        Migrator::up(&db, Some(28)).await.unwrap();
        db.execute_unprepared(
            r#"insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'n', 1, 'vi', 'k');
             insert into chapters (id, novel_id, number, display_number) values (1, 1, 1, 629), (2, 1, 2, 12.5), (3, 1, 3, null);"#,
        )
        .await
        .unwrap();
        Migrator::up(&db, None).await.unwrap();
        let rows: Vec<(Option<i64>, i64)> = db
            .query_all_raw(Statement::from_string(
                db.get_database_backend(),
                "select number_major, number_minor from chapters order by number",
            ))
            .await
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r.try_get_by_index(0).unwrap(),
                    r.try_get_by_index(1).unwrap(),
                )
            })
            .collect();
        assert_eq!(rows, vec![(Some(629), 0), (Some(12), 5), (None, 0)]);
    }

    #[tokio::test]
    async fn old_plain_text_becomes_segments() {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        Migrator::up(&db, Some(BLOCKS_VERSION as u32 - 1))
            .await
            .unwrap();
        db.execute_unprepared(
            r#"insert into authors (id, slug, name) values (1, 'a', 'A');
             insert into novels (id, slug, author_id, original_lang, book_key) values (1, 'n', 1, 'vi', 'k');
             insert into chapters (id, novel_id, number) values (1, 1, 1);
             insert into chapter_translations (chapter_id, lang, source, title, content)
               values (1, 'vi', 'original', 'C1', 'Câu một. Câu hai.' || char(10, 10, 65532) || 'img_1');
             insert into chapter_translations (chapter_id, lang, style, source, state, title, content)
               values (1, 'en', 'natural', 'ai', 'draft', 'C1', '[null,{"type":"img","content":"img_1"}]');"#,
        )
        .await
        .unwrap();
        Migrator::up(&db, None).await.unwrap();
        let rows: Vec<(String, String, i64, String, String)> = db
            .query_all_raw(Statement::from_string(
                db.get_database_backend(),
                "select lang, style, position, type, content from segments
                 order by lang desc, position",
            ))
            .await
            .unwrap()
            .iter()
            .map(|r| {
                (
                    r.try_get_by_index(0).unwrap(),
                    r.try_get_by_index(1).unwrap(),
                    r.try_get_by_index(2).unwrap(),
                    r.try_get_by_index(3).unwrap(),
                    r.try_get_by_index(4).unwrap(),
                )
            })
            .collect();
        let row = |l: &str, s: &str, p, t: &str, c: &str| {
            (
                l.to_string(),
                s.to_string(),
                p,
                t.to_string(),
                c.to_string(),
            )
        };
        assert_eq!(
            rows,
            vec![
                row("vi", "", 0, "text", r#"["Câu một.","Câu hai."]"#),
                row("vi", "", 1, "img", "img_1"),
                row("en", "natural", 1, "img", "img_1"),
            ]
        );
        let left = db
            .query_one_raw(Statement::from_string(
                db.get_database_backend(),
                "select count(*) from chapter_translations where content <> ''",
            ))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(left.try_get_by_index::<i64>(0).unwrap(), 0);
    }
}
