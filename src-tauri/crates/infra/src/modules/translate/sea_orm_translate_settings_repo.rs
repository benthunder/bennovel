use crate::db_err;
use crate::entities::{ai_book_pref, sync_state};
use bennovel_core::modules::translate::{Prefs, TranslateSettingsRepo};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::OnConflict;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// `TranslateSettingsRepo` on the library file through SeaORM.
pub struct SeaOrmTranslateSettingsRepo {
    db: DatabaseConnection,
}

impl SeaOrmTranslateSettingsRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

impl TranslateSettingsRepo for SeaOrmTranslateSettingsRepo {
    async fn prefs(&self, novel_id: i64) -> Result<Option<Prefs>, AppError> {
        let row = ai_book_pref::Entity::find_by_id(novel_id)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|r| Prefs {
            genre: r.genre,
            instructions: r.instructions,
        }))
    }

    async fn set_prefs(&self, novel_id: i64, prefs: &Prefs) -> Result<(), AppError> {
        let row = ai_book_pref::ActiveModel {
            novel_id: Set(novel_id),
            genre: Set(prefs.genre.clone()),
            instructions: Set(prefs.instructions.clone()),
        };
        let upsert = OnConflict::column(ai_book_pref::Column::NovelId)
            .update_columns([
                ai_book_pref::Column::Genre,
                ai_book_pref::Column::Instructions,
            ])
            .to_owned();
        ai_book_pref::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn setting(&self, key: &str) -> Result<Option<String>, AppError> {
        let row = sync_state::Entity::find_by_id(key)
            .one(&self.db)
            .await
            .map_err(db_err)?;
        Ok(row.map(|r| r.value))
    }

    async fn set_setting(&self, key: &str, value: &str) -> Result<(), AppError> {
        let row = sync_state::ActiveModel {
            key: Set(key.to_string()),
            value: Set(value.to_string()),
        };
        let upsert = OnConflict::column(sync_state::Column::Key)
            .update_column(sync_state::Column::Value)
            .to_owned();
        sync_state::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, test_db};
    use bennovel_core::modules::translate::TranslateSettingsService;

    #[tokio::test]
    async fn keeps_prefs_and_settings_replacing_older_ones() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        let repo = SeaOrmTranslateSettingsRepo::new(db);
        assert_eq!(repo.prefs(1).await.unwrap(), None);
        for genre in ["wuxia", "xianxia"] {
            let p = Prefs {
                genre: genre.into(),
                instructions: String::new(),
            };
            repo.set_prefs(1, &p).await.unwrap();
        }
        assert_eq!(repo.prefs(1).await.unwrap().unwrap().genre, "xianxia");
        repo.set_setting("k", "1").await.unwrap();
        repo.set_setting("k", "2").await.unwrap();
        assert_eq!(repo.setting("k").await.unwrap().as_deref(), Some("2"));
        assert_eq!(repo.setting("none").await.unwrap(), None);
    }

    #[tokio::test]
    async fn the_settings_service_runs_through_sea_orm() {
        let service =
            TranslateSettingsService::new(SeaOrmTranslateSettingsRepo::new(test_db().await));
        assert_eq!(service.set_parallel(42).await.unwrap().value, 10);
        assert_eq!(service.parallel().await.unwrap().value, 10);
    }
}
