use crate::db_err;
use crate::entities::{cast_address, cast_address_raw, cast_person, chapter};
use bennovel_core::modules::cast::{CastAddress, CastPair, CastPerson, CastRepo};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait, Condition, DatabaseConnection, EntityTrait, QueryFilter, QueryOrder, QuerySelect,
};
use std::collections::HashMap;

/// `CastRepo` on the library file through SeaORM.
pub struct SeaOrmCastRepo {
    db: DatabaseConnection,
}

impl SeaOrmCastRepo {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }
}

/// An upsert keeping the saved word where the new one is empty, written only when the
/// row's chapter is not before the saved one's.
// why: SeaORM has no "keep the old value when the new is empty" nor a conditional
// upsert, so the update and its condition are SQL expressions.
fn upsert(table: &str, keys: &[&str], words: &[&str]) -> OnConflict {
    let mut on = OnConflict::columns(keys.iter().map(|k| sea_orm::sea_query::Alias::new(*k)));
    for w in words {
        let expr = format!("case when excluded.{w} <> '' then excluded.{w} else {table}.{w} end");
        on.value(sea_orm::sea_query::Alias::new(*w), Expr::cust(expr));
    }
    on.value(
        sea_orm::sea_query::Alias::new("chapter"),
        Expr::cust("excluded.chapter"),
    )
    .value(
        sea_orm::sea_query::Alias::new("updated_at"),
        Expr::cust("excluded.updated_at"),
    )
    .action_and_where(Expr::cust(format!(
        "coalesce(excluded.chapter, 0) >= coalesce({table}.chapter, 0)"
    )));
    on
}

impl CastRepo for SeaOrmCastRepo {
    async fn chapter_number(&self, chapter_id: i64) -> Result<Option<i64>, AppError> {
        chapter::Entity::find_by_id(chapter_id)
            .select_only()
            .column(chapter::Column::Number)
            .into_tuple()
            .one(&self.db)
            .await
            .map_err(db_err)
    }

    async fn keep_person(
        &self,
        novel_id: i64,
        p: &CastPerson,
        chapter: Option<i64>,
        now: i64,
    ) -> Result<usize, AppError> {
        let row = cast_person::ActiveModel {
            novel_id: Set(novel_id),
            name: Set(p.name.clone()),
            gender: Set(p.gender.clone()),
            age: Set(p.age.clone()),
            chapter: Set(chapter),
            updated_at: Set(now),
        };
        let on = upsert("cast_people", &["novel_id", "name"], &["gender", "age"]);
        let n = cast_person::Entity::insert(row)
            .on_conflict(on)
            .exec_without_returning(&self.db)
            .await
            .map_err(db_err)?;
        Ok(n as usize)
    }

    async fn keep_address(
        &self,
        novel_id: i64,
        lang: Option<&str>,
        a: &CastAddress,
        chapter: Option<i64>,
        now: i64,
    ) -> Result<usize, AppError> {
        let n = match lang {
            None => {
                let row = cast_address_raw::ActiveModel {
                    novel_id: Set(novel_id),
                    from_name: Set(a.from.clone()),
                    to_name: Set(a.to.clone()),
                    self_term: Set(a.self_term.clone()),
                    other_term: Set(a.other_term.clone()),
                    tone: Set(a.tone.clone()),
                    chapter: Set(chapter),
                    updated_at: Set(now),
                };
                let keys = ["novel_id", "from_name", "to_name"];
                let on = upsert(
                    "cast_address_raw",
                    &keys,
                    &["self_term", "other_term", "tone"],
                );
                cast_address_raw::Entity::insert(row)
                    .on_conflict(on)
                    .exec_without_returning(&self.db)
                    .await
            }
            Some(lang) => {
                let row = cast_address::ActiveModel {
                    novel_id: Set(novel_id),
                    lang: Set(lang.into()),
                    from_name: Set(a.from.clone()),
                    to_name: Set(a.to.clone()),
                    self_term: Set(a.self_term.clone()),
                    other_term: Set(a.other_term.clone()),
                    chapter: Set(chapter),
                    updated_at: Set(now),
                };
                let keys = ["novel_id", "lang", "from_name", "to_name"];
                let on = upsert("cast_address", &keys, &["self_term", "other_term"]);
                cast_address::Entity::insert(row)
                    .on_conflict(on)
                    .exec_without_returning(&self.db)
                    .await
            }
        };
        Ok(n.map_err(db_err)? as usize)
    }

    async fn people(&self, novel_id: i64) -> Result<Vec<CastPerson>, AppError> {
        use cast_person::Column as C;
        let rows = cast_person::Entity::find()
            .filter(C::NovelId.eq(novel_id))
            .filter(Condition::any().add(C::Gender.ne("")).add(C::Age.ne("")))
            .order_by_asc(C::Name)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| CastPerson {
                name: r.name,
                gender: r.gender,
                age: r.age,
            })
            .collect())
    }

    async fn pairs(&self, novel_id: i64, lang: &str) -> Result<Vec<CastPair>, AppError> {
        use cast_address_raw::Column as R;
        let raw = cast_address_raw::Entity::find()
            .filter(R::NovelId.eq(novel_id))
            .order_by_asc(R::FromName)
            .order_by_asc(R::ToName)
            .all(&self.db)
            .await
            .map_err(db_err)?;
        use cast_address::Column as T;
        let done: HashMap<(String, String), cast_address::Model> = cast_address::Entity::find()
            .filter(T::NovelId.eq(novel_id))
            .filter(T::Lang.eq(lang))
            .all(&self.db)
            .await
            .map_err(db_err)?
            .into_iter()
            .map(|t| ((t.from_name.clone(), t.to_name.clone()), t))
            .collect();
        Ok(raw
            .into_iter()
            .map(|r| {
                let t = done.get(&(r.from_name.clone(), r.to_name.clone()));
                CastPair {
                    self_term: t.map(|t| t.self_term.clone()),
                    calls: t.map(|t| t.other_term.clone()),
                    from: r.from_name,
                    to: r.to_name,
                    self_raw: r.self_term,
                    calls_raw: r.other_term,
                    tone: r.tone,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};
    use bennovel_core::modules::cast::CastService;

    #[tokio::test]
    async fn keeps_the_cast_through_the_core_service() {
        let db = test_db().await;
        seed_book(&db, 1, "k").await;
        seed_chapters(&db, 1, 2).await;
        let s = CastService::new(SeaOrmCastRepo::new(db));
        let found = vec![
            r#"{"people": [{"name": "林动", "gender": "male", "age": "young adult"},
                {"name": "青竹", "gender": "female", "age": "unknown"}],
              "address": [{"from": "林动", "to": "青竹", "self_raw": "我", "calls_raw": "你",
                "self": "ta", "calls": "nàng", "tone": "intimate"}]}"#
                .to_string(),
        ];
        assert_eq!(s.keep(1, 2, "vi", &found).await.unwrap(), 4);
        let earlier = vec![
            r#"{"address": [{"from": "林动", "to": "青竹", "self_raw": "在下"}]}"#.to_string(),
        ];
        assert_eq!(s.keep(1, 1, "vi", &earlier).await.unwrap(), 0);
        let again =
            vec![r#"{"people": [{"name": "林动", "gender": "", "age": "adult"}]}"#.to_string()];
        assert_eq!(s.keep(1, 2, "vi", &again).await.unwrap(), 1);
        let text = "林动看着青竹。";
        let vi = s.load(1, text, "vi").await.unwrap().prompt(text);
        assert!(vi.contains("- 林动: nam, trưởng thành") && vi.contains("- 青竹: nữ"));
        assert!(vi.contains("- 林动 → 青竹: 我 → ta; 你 → nàng; thân mật"));
        let en = s.load(1, text, "en").await.unwrap().prompt(text);
        assert!(en.contains("- 林动 → 青竹: 我; 你; intimate"));
    }
}
