use crate::entities::global_wiki::{self, ActiveModel, Column, Entity};
use crate::{db_err, new_uid};
use bennovel_core::modules::global_wiki::{
    GlobalEntry, GlobalFields, GlobalVector, GlobalWikiRepo,
};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{Expr, Func};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, Order, QueryFilter, QueryOrder,
};

/// `GlobalWikiRepo` on the library file through SeaORM.
pub struct SeaOrmGlobalWikiRepo {
    db: DatabaseConnection,
}

impl SeaOrmGlobalWikiRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

fn entry(m: global_wiki::Model) -> GlobalEntry {
    GlobalEntry {
        uid: m.uid,
        source: m.source,
        dest: m.dest,
        lang_source: m.lang_source,
        lang_dest: m.lang_dest,
        kind: m.kind,
        extra_info: m.extra_info,
        updated_at: m.updated_at,
    }
}

/// The written columns; the vector is cleared so the translator makes it again.
fn active(f: &GlobalFields, at: i64) -> ActiveModel {
    ActiveModel {
        source: Set(f.source.clone()),
        dest: Set(f.dest.clone()),
        lang_source: Set(f.lang_source.clone()),
        lang_dest: Set(f.lang_dest.clone()),
        kind: Set(f.kind.clone()),
        extra_info: Set(f.extra_info.clone()),
        model: Set(None),
        embedding: Set(None),
        deleted: Set(false),
        updated_at: Set(at),
        ..Default::default()
    }
}

/// A vector as stored: its numbers as little-endian f32 bytes.
fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn from_blob(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

impl GlobalWikiRepo for SeaOrmGlobalWikiRepo {
    async fn list(&self) -> Result<Vec<GlobalEntry>, AppError> {
        // lower() orders like `collate nocase`: both fold ASCII only.
        let rows = Entity::find()
            .filter(Column::Deleted.eq(false))
            .order_by(Func::lower(Expr::col(Column::Source)), Order::Asc)
            .order_by_asc(Column::LangDest)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(entry).collect())
    }

    async fn get(&self, uid: &str) -> Result<Option<GlobalEntry>, AppError> {
        let row = Entity::find()
            .filter(Column::Uid.eq(uid))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(entry))
    }

    async fn find_uid(
        &self,
        source: &str,
        lang_source: &str,
        lang_dest: &str,
    ) -> Result<Option<String>, AppError> {
        let row = Entity::find()
            .filter(Column::Source.eq(source))
            .filter(Column::LangSource.eq(lang_source))
            .filter(Column::LangDest.eq(lang_dest))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|r| r.uid))
    }

    async fn update(&self, uid: &str, fields: &GlobalFields, at: i64) -> Result<bool, AppError> {
        let done = Entity::update_many()
            .set(active(fields, at))
            .filter(Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(done.rows_affected > 0)
    }

    async fn insert(&self, fields: &GlobalFields, at: i64) -> Result<String, AppError> {
        let uid = new_uid(&self.db).await?;
        let mut row = active(fields, at);
        row.uid = Set(uid.clone());
        Entity::insert(row)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(uid)
    }

    async fn remove(&self, uid: &str, at: i64) -> Result<(), AppError> {
        Entity::update_many()
            .col_expr(Column::Deleted, Expr::value(true))
            .col_expr(Column::UpdatedAt, Expr::value(at))
            .filter(Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn unvectored(&self, model: &str) -> Result<Vec<(String, String)>, AppError> {
        let rows = Entity::find()
            .filter(Column::Deleted.eq(false))
            .filter(
                Condition::any()
                    .add(Column::Embedding.is_null())
                    .add(Column::Model.is_null())
                    .add(Column::Model.ne(model)),
            )
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows.into_iter().map(|r| (r.uid, r.source)).collect())
    }

    async fn set_vector(&self, uid: &str, vector: &[f32], model: &str) -> Result<(), AppError> {
        Entity::update_many()
            .col_expr(Column::Embedding, Expr::value(to_blob(vector)))
            .col_expr(Column::Model, Expr::value(model))
            .filter(Column::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn vectored(
        &self,
        lang_source: Option<&str>,
        lang_dest: &str,
        model: &str,
    ) -> Result<Vec<GlobalVector>, AppError> {
        let mut q = Entity::find()
            .filter(Column::Deleted.eq(false))
            .filter(Column::LangDest.eq(lang_dest))
            .filter(Column::Model.eq(model));
        if let Some(src) = lang_source {
            q = q.filter(Column::LangSource.eq(src));
        }
        let rows = q.all(&self.db).await.map_err(db_err)?;
        Ok(rows
            .into_iter()
            .filter_map(|r| {
                Some(GlobalVector {
                    vector: from_blob(&r.embedding?),
                    source: r.source,
                    dest: r.dest,
                    kind: r.kind,
                    extra_info: r.extra_info,
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::test_db;
    use bennovel_core::modules::global_wiki::{GlobalInput, GlobalWikiService};
    use sea_orm::ActiveModelTrait;

    fn fields(source: &str, lang_dest: &str) -> GlobalFields {
        GlobalFields {
            source: source.into(),
            dest: "d".into(),
            lang_source: "en".into(),
            lang_dest: lang_dest.into(),
            kind: "term".into(),
            extra_info: String::new(),
        }
    }

    #[tokio::test]
    async fn lists_live_rows_by_source_ignoring_case() {
        let repo = SeaOrmGlobalWikiRepo::new(test_db().await);
        repo.insert(&fields("b", "vi"), 1).await.unwrap();
        repo.insert(&fields("A", "vi"), 1).await.unwrap();
        repo.insert(&fields("a", "en"), 1).await.unwrap();
        let gone = repo.insert(&fields("c", "vi"), 1).await.unwrap();
        repo.remove(&gone, 2).await.unwrap();
        let rows: Vec<(String, String)> = repo
            .list()
            .await
            .unwrap()
            .into_iter()
            .map(|e| (e.source, e.lang_dest))
            .collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2], ("b".into(), "vi".into()));
        let removed = repo.get(&gone).await.unwrap().unwrap();
        assert_eq!(removed.updated_at, 2);
    }

    #[tokio::test]
    async fn update_clears_the_vector_and_brings_a_row_back() {
        let db = test_db().await;
        let repo = SeaOrmGlobalWikiRepo::new(db.clone());
        let uid = repo.insert(&fields("Wudang", "vi"), 1).await.unwrap();
        let mut row: ActiveModel = Entity::find()
            .filter(Column::Uid.eq(&uid))
            .one(&db)
            .await
            .unwrap()
            .unwrap()
            .into();
        row.embedding = Set(Some(vec![1, 2]));
        row.model = Set(Some("m".into()));
        row.deleted = Set(true);
        row.update(&db).await.unwrap();

        assert!(repo.update(&uid, &fields("Wudang", "vi"), 3).await.unwrap());
        let m = Entity::find()
            .filter(Column::Uid.eq(&uid))
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (m.embedding, m.model, m.deleted, m.updated_at),
            (None, None, false, 3)
        );
        assert!(!repo.update("nope", &fields("x", "vi"), 3).await.unwrap());
    }

    #[tokio::test]
    async fn the_service_saves_and_finds_through_sea_orm() {
        let repo = SeaOrmGlobalWikiRepo::new(test_db().await);
        let s = GlobalWikiService::new(repo);
        let input = |dest: &str| GlobalInput {
            source: "Wudang".into(),
            dest: dest.into(),
            lang_source: "en".into(),
            lang_dest: "vi".into(),
            ..Default::default()
        };
        let a = s.save(input("Võ Đang")).await.unwrap();
        let b = s.save(input("Phái Võ Đang")).await.unwrap();
        assert_eq!(a.uid, b.uid);
        assert_eq!(b.kind, "term");
        assert_eq!(s.list().await.unwrap(), vec![b]);
    }

    #[tokio::test]
    async fn vectors_are_kept_and_read_back_by_language() {
        let repo = SeaOrmGlobalWikiRepo::new(test_db().await);
        let uid = repo.insert(&fields("Wudang", "vi"), 1).await.unwrap();
        let gone = repo.insert(&fields("Emei", "vi"), 1).await.unwrap();
        repo.remove(&gone, 2).await.unwrap();
        assert_eq!(
            repo.unvectored("m").await.unwrap(),
            vec![(uid.clone(), "Wudang".into())]
        );
        repo.set_vector(&uid, &[0.5, -1.0], "m").await.unwrap();
        assert!(repo.unvectored("m").await.unwrap().is_empty());
        assert_eq!(repo.unvectored("other").await.unwrap().len(), 1);
        let rows = repo.vectored(Some("en"), "vi", "m").await.unwrap();
        assert_eq!(rows[0].vector, vec![0.5, -1.0]);
        assert_eq!(repo.vectored(None, "vi", "m").await.unwrap().len(), 1);
        assert!(repo
            .vectored(Some("ko"), "vi", "m")
            .await
            .unwrap()
            .is_empty());
        assert!(repo.vectored(None, "en", "m").await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_service_finds_a_text_s_rows_through_sea_orm() {
        let s = GlobalWikiService::new(SeaOrmGlobalWikiRepo::new(test_db().await));
        s.save(GlobalInput {
            source: "Wudang Sect".into(),
            dest: "Phái Võ Đang".into(),
            lang_source: "en".into(),
            lang_dest: "vi".into(),
            ..Default::default()
        })
        .await
        .unwrap();
        let text = "He left for the Wudang Sect.";
        let h = s.hits(text, "en", "vi").await.unwrap();
        assert_eq!(
            h.pairs(),
            vec![("Wudang Sect".into(), "Phái Võ Đang".into())]
        );
    }
}
