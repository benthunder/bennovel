//! Helpers for inbound Tauri adapters only: the core never sees an `AppHandle`.

use crate::library::db;
use bennovel_core::shared::{library_file, AppError};
use bennovel_infra::{connect, DatabaseConnection};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

pub fn user_db_path<R: Runtime>(app: &AppHandle<R>, user: &str) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(library_file(&dir, user))
}

pub async fn user_db<R: Runtime>(
    app: &AppHandle<R>,
    user: &str,
) -> Result<DatabaseConnection, AppError> {
    open_library(&user_db_path(app, user)?).await
}

/// Migrates a library file, then opens it with SeaORM.
// why: the schema is still owned by the legacy rusqlite migrations (db::open).
pub async fn open_library(path: &Path) -> Result<DatabaseConnection, AppError> {
    let file = path.to_path_buf();
    tokio::task::spawn_blocking(move || db::open(&file).map(drop))
        .await
        .map_err(|e| AppError::Other(e.to_string()))?
        .map_err(|e| AppError::Db(e.to_string()))?;
    connect(path).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use bennovel_infra::entities::{
        ai_book, ai_book_pref, ai_job, ai_part, author, cast_address, cast_address_raw,
        cast_person, chapter, chapter_image, chapter_translation, chapter_wiki_fact, global_wiki,
        glossary_entry, llm_config, novel, novel_translation, reading_history, rule_list, segment,
        sync_state, tombstone, wiki_book, wiki_chapter, wiki_entry, wiki_merge_block,
        wiki_merge_skip, wiki_note, wiki_relation,
    };
    use sea_orm::EntityTrait;

    async fn migrated() -> DatabaseConnection {
        let path =
            crate::book::test_dir().join(format!("open-library-{}.sqlite3", std::process::id()));
        for ext in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
        }
        open_library(&path).await.unwrap()
    }

    #[tokio::test]
    async fn every_entity_reads_from_a_migrated_library() {
        let db = migrated().await;
        ai_book::Entity::find().one(&db).await.unwrap();
        ai_book_pref::Entity::find().one(&db).await.unwrap();
        ai_job::Entity::find().one(&db).await.unwrap();
        ai_part::Entity::find().one(&db).await.unwrap();
        glossary_entry::Entity::find().one(&db).await.unwrap();
        llm_config::Entity::find().one(&db).await.unwrap();
        cast_person::Entity::find().one(&db).await.unwrap();
        cast_address::Entity::find().one(&db).await.unwrap();
        cast_address_raw::Entity::find().one(&db).await.unwrap();
        author::Entity::find().one(&db).await.unwrap();
        chapter::Entity::find().one(&db).await.unwrap();
        chapter_image::Entity::find().one(&db).await.unwrap();
        chapter_translation::Entity::find().one(&db).await.unwrap();
        chapter_wiki_fact::Entity::find().one(&db).await.unwrap();
        global_wiki::Entity::find().one(&db).await.unwrap();
        novel::Entity::find().one(&db).await.unwrap();
        novel_translation::Entity::find().one(&db).await.unwrap();
        reading_history::Entity::find().one(&db).await.unwrap();
        rule_list::Entity::find().one(&db).await.unwrap();
        segment::Entity::find().one(&db).await.unwrap();
        sync_state::Entity::find().one(&db).await.unwrap();
        tombstone::Entity::find().one(&db).await.unwrap();
        wiki_book::Entity::find().one(&db).await.unwrap();
        wiki_chapter::Entity::find().one(&db).await.unwrap();
        wiki_entry::Entity::find().one(&db).await.unwrap();
        wiki_merge_skip::Entity::find().one(&db).await.unwrap();
        wiki_merge_block::Entity::find().one(&db).await.unwrap();
        wiki_note::Entity::find().one(&db).await.unwrap();
        wiki_relation::Entity::find().one(&db).await.unwrap();
    }
}
