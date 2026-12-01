use crate::db_err;
use crate::entities::{genre_org_suffix, genre_term, genre_term_vector};
use bennovel_core::modules::genre_terms::GenreTermsStore;
use bennovel_core::shared::AppError;
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use std::collections::HashMap;

/// `GenreTermsStore` on the genre terms file (`GenreTermsFile`) through SeaORM.
pub struct SeaOrmGenreTermsStore {
    db: DatabaseConnection,
}

impl SeaOrmGenreTermsStore {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    async fn of(&self, genre: &str, lang: &str) -> Result<Vec<(String, String)>, AppError> {
        genre_term::Entity::find()
            .select_only()
            .columns([genre_term::Column::Term, genre_term::Column::Value])
            .filter(genre_term::Column::Genre.eq(genre))
            .filter(genre_term::Column::Lang.eq(lang))
            .order_by_asc(genre_term::Column::Term)
            .into_tuple()
            .all(&self.db)
            .await
            .map_err(db_err)
    }
}

impl GenreTermsStore for SeaOrmGenreTermsStore {
    async fn terms(
        &self,
        genre: &str,
        fallback: &str,
        lang: &str,
    ) -> Result<Vec<(String, String)>, AppError> {
        let mut rows = self.of(genre, lang).await?;
        if genre != fallback {
            rows.extend(self.of(fallback, lang).await?);
        }
        Ok(rows)
    }

    async fn org_suffixes(&self) -> Result<Vec<[String; 6]>, AppError> {
        let rows = genre_org_suffix::Entity::find()
            .order_by_asc(genre_org_suffix::Column::Id)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| [r.vi, r.en, r.zh, r.ko, r.ja, r.meaning])
            .collect())
    }

    async fn vectors(&self) -> Result<HashMap<String, Vec<f32>>, AppError> {
        let rows = genre_term_vector::Entity::find()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let v = r
                    .embedding
                    .chunks_exact(4)
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect();
                (r.term, v)
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::genre_terms::GenreTermsFile;
    use crate::testing::{genre_terms_path, GENRE_DATA};
    use bennovel_core::modules::genre_terms::GenreTermsService;

    async fn store() -> SeaOrmGenreTermsStore {
        let file = GenreTermsFile::new(&genre_terms_path());
        file.build(&GENRE_DATA).await.unwrap();
        SeaOrmGenreTermsStore::new(file.open().await.unwrap())
    }

    #[tokio::test]
    async fn reads_the_genre_then_the_fallback() {
        let s = store().await;
        let rows = s.terms("wuxia", "global", "vi").await.unwrap();
        let terms: Vec<&str> = rows.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(terms, vec!["Vo Dang Tong", "师兄", "Tu Xuyen", "四川"]);
        assert_eq!(s.org_suffixes().await.unwrap()[0][2], "派");
        assert_eq!(
            s.vectors().await.unwrap().len(),
            2,
            "Vo Dang Tong, Tu Xuyen"
        );
    }

    #[tokio::test]
    async fn the_service_loads_and_finds_through_sea_orm() {
        let s = GenreTermsService::new(store().await);
        let mut t = s.load("wuxia", "vi").await.unwrap();
        assert_eq!(
            t.found("师兄 四川"),
            vec![("师兄", "sư huynh"), ("四川", "Tứ Xuyên")]
        );
        assert_eq!(s.near(&mut t, "Hắn tới Vo Dang Tông.").await.unwrap(), 1);
    }
}
