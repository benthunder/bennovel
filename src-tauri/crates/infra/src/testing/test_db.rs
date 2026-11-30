use crate::connect;
use crate::entities::{
    ai_book, ai_book_pref, ai_job, ai_part, author, cast_address, cast_address_raw, cast_person,
    chapter, chapter_image, chapter_translation, chapter_wiki_fact, global_wiki, glossary_entry,
    llm_config, novel, novel_translation, reading_history, rule_list, segment, sync_state,
    tombstone, wiki_book, wiki_chapter, wiki_entry, wiki_merge_block, wiki_merge_skip, wiki_note,
    wiki_relation,
};
use sea_orm::{ConnectionTrait, DatabaseConnection, EntityTrait, Schema};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A fresh library file of its own for each call, with every entity's table.
pub async fn test_db() -> DatabaseConnection {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join("bennovel-infra-tests");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("db-{}-{n}.sqlite3", std::process::id()));
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
    let db = connect(&path).await.expect("test db");
    // Parents before children, for the foreign keys.
    create(&db, author::Entity).await;
    create(&db, llm_config::Entity).await;
    create(&db, novel::Entity).await;
    create(&db, cast_person::Entity).await;
    create(&db, cast_address_raw::Entity).await;
    create(&db, cast_address::Entity).await;
    create(&db, ai_book::Entity).await;
    create(&db, ai_book_pref::Entity).await;
    create(&db, novel_translation::Entity).await;
    create(&db, chapter::Entity).await;
    create(&db, chapter_image::Entity).await;
    create(&db, ai_part::Entity).await;
    create(&db, chapter_translation::Entity).await;
    create(&db, segment::Entity).await;
    create(&db, chapter_wiki_fact::Entity).await;
    create(&db, wiki_chapter::Entity).await;
    create(&db, ai_job::Entity).await;
    create(&db, reading_history::Entity).await;
    create(&db, rule_list::Entity).await;
    create(&db, tombstone::Entity).await;
    create(&db, sync_state::Entity).await;
    create(&db, global_wiki::Entity).await;
    create(&db, glossary_entry::Entity).await;
    create(&db, wiki_entry::Entity).await;
    create(&db, wiki_relation::Entity).await;
    create(&db, wiki_book::Entity).await;
    create(&db, wiki_note::Entity).await;
    create(&db, wiki_merge_skip::Entity).await;
    create(&db, wiki_merge_block::Entity).await;
    db
}

async fn create<E: EntityTrait>(db: &DatabaseConnection, entity: E) {
    let schema = Schema::new(db.get_database_backend());
    db.execute(&schema.create_table_from_entity(entity))
        .await
        .expect("create table");
    // Composite unique keys (`unique_key`) come as separate indexes.
    for index in schema.create_index_from_entity(entity) {
        db.execute(&index).await.expect("create index");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn each_call_starts_empty() {
        let db = test_db().await;
        assert!(novel::Entity::find().all(&db).await.unwrap().is_empty());
        assert!(rule_list::Entity::find().all(&db).await.unwrap().is_empty());
    }
}
