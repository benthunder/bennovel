use crate::entities::{genre_org_suffix, genre_term, genre_term_vector, genre_terms_meta};
use crate::{db_err, BUSY_TIMEOUT};
use bennovel_core::modules::genre_terms::GenreData;
use bennovel_core::shared::AppError;
use sea_orm::sqlx::sqlite::SqliteJournalMode;
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseConnection, EntityTrait, Schema,
    TransactionTrait,
};
use std::path::{Path, PathBuf};

/// Rows written in one insert.
const CHUNK: usize = 500;

/// The SQLite file the shared genre terms are kept in, built from the data the app
/// carries and built again when that data changes.
pub struct GenreTermsFile {
    path: PathBuf,
}

impl GenreTermsFile {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
        }
    }

    /// The file, read only.
    pub async fn open(&self) -> Result<DatabaseConnection, AppError> {
        connect(&self.path, false).await
    }

    /// Builds the file unless it already holds `data`.
    pub async fn ensure(&self, data: &GenreData) -> Result<(), AppError> {
        if self.stamp().await == Some((data.version().to_string(), data.hash())) {
            return Ok(());
        }
        self.build(data).await
    }

    /// Writes the file from `data`. It is built next to it and moved in place, so a
    /// reader never sees half a file.
    pub async fn build(&self, data: &GenreData) -> Result<(), AppError> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let tmp = self.path.with_extension("sqlite.tmp");
        let _ = std::fs::remove_file(&tmp);
        let db = connect(&tmp, true).await?;
        let r = fill(&db, data).await;
        let closed = db.close().await.map_err(db_err);
        if let Err(e) = r.and(closed) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        std::fs::rename(&tmp, &self.path).map_err(io)
    }

    /// The file's (version, data hash), if it is a file built here.
    async fn stamp(&self) -> Option<(String, String)> {
        if !self.path.exists() {
            return None;
        }
        let db = self.open().await.ok()?;
        let get = |k: &'static str| {
            let db = &db;
            async move {
                genre_terms_meta::Entity::find_by_id(k)
                    .one(db)
                    .await
                    .ok()
                    .flatten()
                    .map(|m| m.value)
            }
        };
        let stamp = Some((get("version").await?, get("data_hash").await?));
        let _ = db.close().await;
        stamp
    }
}

fn io(e: std::io::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// A file without WAL (it is moved in place whole), read only unless `create`.
async fn connect(path: &Path, create: bool) -> Result<DatabaseConnection, AppError> {
    let file = path.to_path_buf();
    let mut opts = ConnectOptions::new("sqlite:genre-terms.sqlite");
    opts.max_connections(1)
        .min_connections(0)
        .sqlx_logging(false)
        .map_sqlx_sqlite_opts(move |o| {
            o.filename(&file)
                .create_if_missing(create)
                .read_only(!create)
                .busy_timeout(BUSY_TIMEOUT)
                .journal_mode(SqliteJournalMode::Delete)
        });
    Database::connect(opts).await.map_err(db_err)
}

/// Creates the file's tables from the entities.
pub(crate) async fn create_tables(db: &DatabaseConnection) -> Result<(), AppError> {
    let schema = Schema::new(db.get_database_backend());
    for stmt in [
        schema.create_table_from_entity(genre_terms_meta::Entity),
        schema.create_table_from_entity(genre_term::Entity),
        schema.create_table_from_entity(genre_term_vector::Entity),
        schema.create_table_from_entity(genre_org_suffix::Entity),
    ] {
        db.execute(&stmt).await.map_err(db_err)?;
    }
    // Composite unique keys (`unique_key`) come as separate indexes.
    for index in schema.create_index_from_entity(genre_term::Entity) {
        db.execute(&index).await.map_err(db_err)?;
    }
    Ok(())
}

async fn fill(db: &DatabaseConnection, data: &GenreData) -> Result<(), AppError> {
    let other = AppError::Other;
    let rows = data.rows().map_err(other)?;
    let suffixes = data.suffix_rows().map_err(other)?;
    create_tables(db).await?;
    let tx = db.begin().await.map_err(db_err)?;
    let terms: Vec<genre_term::ActiveModel> = rows
        .iter()
        .flat_map(|(genre, file, r)| {
            r.values
                .iter()
                .map(move |(lang, value)| genre_term::ActiveModel {
                    genre: Set(genre.to_string()),
                    term: Set(r.term.clone()),
                    src: Set(r.src.clone()),
                    kind: Set(r.kind.clone()),
                    lang: Set(lang.clone()),
                    value: Set(value.clone()),
                    note: Set(Some(r.note.clone()).filter(|n| !n.is_empty())),
                    file: Set(file.to_string()),
                    ..Default::default()
                })
        })
        .collect();
    // why: a term listed twice in a genre keeps its first row.
    let key = [
        genre_term::Column::Genre,
        genre_term::Column::Term,
        genre_term::Column::Lang,
    ];
    for chunk in terms.chunks(CHUNK) {
        genre_term::Entity::insert_many(chunk.to_vec())
            .on_conflict_do_nothing_on(key)
            .exec_without_returning(&tx)
            .await
            .map_err(db_err)?;
    }
    let vectors: Vec<genre_term_vector::ActiveModel> =
        GenreData::vectors(rows.iter().map(|(_, _, r)| r.term.as_str()))
            .into_iter()
            .map(|(term, v)| genre_term_vector::ActiveModel {
                term: Set(term),
                embedding: Set(v.iter().flat_map(|f| f.to_le_bytes()).collect()),
            })
            .collect();
    for chunk in vectors.chunks(CHUNK) {
        genre_term_vector::Entity::insert_many(chunk.to_vec())
            .exec_without_returning(&tx)
            .await
            .map_err(db_err)?;
    }
    let suffixes =
        suffixes.into_iter().map(
            |[vi, en, zh, ko, ja, meaning]| genre_org_suffix::ActiveModel {
                vi: Set(vi),
                en: Set(en),
                zh: Set(zh),
                ko: Set(ko),
                ja: Set(ja),
                meaning: Set(meaning),
                ..Default::default()
            },
        );
    genre_org_suffix::Entity::insert_many(suffixes)
        .exec_without_returning(&tx)
        .await
        .map_err(db_err)?;
    let meta = [
        ("version", data.version().to_string()),
        ("data_hash", data.hash()),
    ]
    .map(|(k, v)| genre_terms_meta::ActiveModel {
        key: Set(k.into()),
        value: Set(v),
    });
    genre_terms_meta::Entity::insert_many(meta)
        .exec_without_returning(&tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{genre_terms_path, GENRE_DATA};
    use sea_orm::{ColumnTrait, PaginatorTrait, QueryFilter};

    #[tokio::test]
    async fn builds_once_and_again_when_the_data_changes() {
        let file = GenreTermsFile::new(&genre_terms_path());
        file.ensure(&GENRE_DATA).await.unwrap();
        let db = file.open().await.unwrap();
        let n = genre_term::Entity::find().count(&db).await.unwrap();
        // 师兄 twice in the file: the first row is kept.
        assert_eq!(n, 4);
        let first = genre_term::Entity::find()
            .filter(genre_term::Column::Term.eq("师兄"))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.value, "sư huynh");
        assert_eq!(
            genre_term_vector::Entity::find().count(&db).await.unwrap(),
            2
        );
        db.close().await.unwrap();
        assert_eq!(
            file.stamp().await,
            Some((GENRE_DATA.version().into(), GENRE_DATA.hash()))
        );

        let newer = GenreData {
            version: "8",
            ..GENRE_DATA
        };
        file.ensure(&newer).await.unwrap();
        assert_eq!(file.stamp().await.unwrap().0, "8");
    }

    #[tokio::test]
    async fn a_bad_file_leaves_the_old_one_alone() {
        let file = GenreTermsFile::new(&genre_terms_path());
        file.build(&GENRE_DATA).await.unwrap();
        let bad = GenreData {
            sources: &[("g", "bad.tsv", "term\tvi\nA\t\n")],
            ..GENRE_DATA
        };
        assert!(file.build(&bad).await.is_err());
        assert!(file.stamp().await.is_some());
    }
}
