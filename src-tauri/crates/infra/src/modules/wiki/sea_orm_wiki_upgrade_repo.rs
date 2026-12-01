//! `WikiUpgradeRepo` for `SeaOrmWikiRepo`: the reads and writes of the wiki cleanups
//! an upgraded library runs once.

use super::sea_orm_wiki_repo::{entry_select, json, map_json, SeaOrmWikiRepo};
use super::wiki_entry_row::WikiEntryRow;
use crate::db_err;
use crate::entities::{wiki_entry, wiki_relation};
use bennovel_core::modules::wiki::noun_rules::heading_paragraph;
use bennovel_core::modules::wiki::{WikiEntry, WikiUpgradeRepo};
use bennovel_core::shared::AppError;
use sea_orm::sea_query::Expr;
use sea_orm::{
    ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Statement,
};
use std::collections::{BTreeMap, HashSet};

impl WikiUpgradeRepo for SeaOrmWikiRepo {
    async fn wiki_books(&self) -> Result<Vec<i64>, AppError> {
        use wiki_entry::Column as C;
        wiki_entry::Entity::find()
            .select_only()
            .column(C::NovelId)
            .distinct()
            .order_by_asc(C::NovelId)
            .into_tuple::<i64>()
            .all(&self.db)
            .await
            .map_err(db_err)
    }

    async fn every_entry(&self) -> Result<Vec<(i64, WikiEntry)>, AppError> {
        let rows = entry_select()
            .order_by_asc(wiki_entry::Column::Id)
            .into_model::<WikiEntryRow>()
            .all(&self.db)
            .await
            .map_err(db_err)?;
        Ok(rows
            .into_iter()
            .map(|r| (r.novel_id, WikiEntry::from(r)))
            .collect())
    }

    async fn chapter_titles(&self, novel_id: i64) -> Result<HashSet<String>, AppError> {
        // why: a self-join of `segments` on the next position, which SeaORM's query
        // builder can't express on one entity.
        let stmt = Statement::from_sql_and_values(
            self.db.get_database_backend(),
            "select s.content as head, n.content as title from segments s
               join chapters c on c.id = s.chapter_id
               join segments n on n.chapter_id = s.chapter_id and n.lang = s.lang
                 and n.style = s.style and n.position = s.position + 1
             where c.novel_id = ? and s.type = 'text' and length(s.content) < 80
               and length(n.content) < 300",
            [novel_id.into()],
        );
        let rows = self.db.query_all_raw(stmt).await.map_err(db_err)?;
        let mut titles = HashSet::new();
        for r in rows {
            let head: String = r.try_get("", "head").map_err(db_err)?;
            let title: String = r.try_get("", "title").map_err(db_err)?;
            if !heading_paragraph(&head) {
                continue;
            }
            if let Ok([one]) = serde_json::from_str::<Vec<String>>(&title).as_deref() {
                titles.insert(one.trim().to_lowercase());
            }
        }
        Ok(titles)
    }

    async fn rename_entry(
        &self,
        uid: &str,
        name: &str,
        names: &BTreeMap<String, String>,
        aliases: &[String],
        at: i64,
    ) -> Result<bool, AppError> {
        use wiki_entry::Column as C;
        let Some(row) = wiki_entry::Entity::find()
            .filter(C::Uid.eq(uid))
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(false);
        };
        let taken = wiki_entry::Entity::find()
            .filter(C::NovelId.eq(row.novel_id))
            .filter(C::Name.eq(name))
            .filter(C::Uid.ne(uid))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        if taken.is_some() {
            return Ok(false);
        }
        wiki_entry::Entity::update_many()
            .col_expr(C::Name, Expr::value(name))
            .col_expr(C::Names, Expr::value(map_json(names)))
            .col_expr(C::Aliases, Expr::value(json(aliases)))
            .col_expr(C::UpdatedAt, Expr::value(at))
            .filter(C::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(true)
    }

    async fn set_relation_words(
        &self,
        uid: &str,
        kind: &str,
        labels: &BTreeMap<String, String>,
        note: &str,
    ) -> Result<bool, AppError> {
        use wiki_relation::Column as C;
        let Some(r) = wiki_relation::Entity::find()
            .filter(C::Uid.eq(uid))
            .one(&self.db)
            .await
            .map_err(db_err)?
        else {
            return Ok(false);
        };
        let labels = map_json(labels);
        if r.kind == kind && r.labels == labels && r.note == note {
            return Ok(false);
        }
        let clash = wiki_relation::Entity::find()
            .filter(C::FromUid.eq(r.from_uid))
            .filter(C::ToUid.eq(r.to_uid))
            .filter(C::Kind.eq(kind))
            .filter(C::Uid.ne(uid))
            .one(&self.db)
            .await
            .map_err(db_err)?;
        if clash.is_some() {
            return Ok(false);
        }
        wiki_relation::Entity::update_many()
            .col_expr(C::Kind, Expr::value(kind))
            .col_expr(C::Labels, Expr::value(labels))
            .col_expr(C::Note, Expr::value(note))
            .filter(C::Uid.eq(uid))
            .exec(&self.db)
            .await
            .map_err(db_err)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_wiki_entry, seed_wiki_relation, test_db};
    use bennovel_core::modules::wiki::{WikiEntryStore, WikiReader};

    async fn seeded() -> SeaOrmWikiRepo {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_book(&db, 2, "k2").await;
        seed_wiki_entry(&db, 1, "a", "Lin", Some(1)).await;
        seed_wiki_entry(&db, 1, "b", "Mo", None).await;
        seed_wiki_entry(&db, 2, "z", "Ba", None).await;
        seed_wiki_relation(&db, 1, "ab", "a", "b", Some(1)).await;
        SeaOrmWikiRepo::new(db)
    }

    #[tokio::test]
    async fn lists_the_books_and_every_entry_with_its_book() {
        let repo = seeded().await;
        repo.remove_entries(&["b".to_string()], 9).await.unwrap();
        assert_eq!(repo.wiki_books().await.unwrap(), [1, 2]);
        let all: Vec<(i64, String)> = repo
            .every_entry()
            .await
            .unwrap()
            .into_iter()
            .map(|(b, e)| (b, e.uid))
            .collect();
        assert_eq!(all, [(1, "a".into()), (1, "b".into()), (2, "z".into())]);
    }

    #[tokio::test]
    async fn a_rename_never_takes_another_entrys_name() {
        let repo = seeded().await;
        let names = BTreeMap::from([("vi".to_string(), "Lâm".to_string())]);
        assert!(!repo.rename_entry("a", "Mo", &names, &[], 5).await.unwrap());
        assert!(repo
            .rename_entry("a", "林", &names, &["Lin".into()], 5)
            .await
            .unwrap());
        let a = repo.entry("a").await.unwrap().unwrap().1;
        assert_eq!(
            (a.name.as_str(), a.aliases.clone()),
            ("林", vec!["Lin".to_string()])
        );
        assert_eq!(a.names, names);
    }

    #[tokio::test]
    async fn relation_words_change_only_when_new_and_free() {
        let repo = seeded().await;
        let r = repo.relations(1).await.unwrap().remove(0);
        assert!(!repo
            .set_relation_words("ab", &r.kind, &r.labels, &r.note)
            .await
            .unwrap());
        assert!(repo
            .set_relation_words("ab", "ally_of", &BTreeMap::new(), "Bạn.")
            .await
            .unwrap());
        let r = repo.relations(1).await.unwrap().remove(0);
        assert_eq!((r.kind.as_str(), r.note.as_str()), ("ally_of", "Bạn."));
    }

    #[tokio::test]
    async fn titles_follow_a_heading_paragraph() {
        let repo = seeded().await;
        crate::testing::seed_chapters(&repo.db, 1, 1).await;
        let chapter: i64 = crate::entities::chapter::Entity::find()
            .one(&repo.db)
            .await
            .unwrap()
            .unwrap()
            .id;
        let at = bennovel_core::modules::translate::ChapterVersion {
            chapter_id: chapter,
            lang: "en".into(),
            style: String::new(),
        };
        let blocks = ["Chapter 350", "Those Who Leave", "Then a long paragraph."].map(String::from);
        crate::put_blocks(&repo.db, &at, 0, &blocks).await.unwrap();
        let titles = repo.chapter_titles(1).await.unwrap();
        assert_eq!(titles, HashSet::from(["those who leave".to_string()]));
    }

    #[tokio::test]
    async fn the_upgrade_service_cleans_an_old_wiki_through_the_adapter() {
        use super::super::{SeaOrmChapterFactsRepo, SeaOrmTranslationRewriter};
        use bennovel_core::modules::wiki::{WikiMergeService, WikiUpgradeService};
        use bennovel_core::testing::FakeNameIndex;
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_wiki_entry(&db, 1, "h", "Chapter 12", None).await;
        seed_wiki_entry(&db, 1, "a", "Lin", None).await;
        let service = WikiUpgradeService::new(WikiMergeService::new(
            SeaOrmWikiRepo::new(db.clone()),
            SeaOrmChapterFactsRepo::new(db.clone()),
            FakeNameIndex::default(),
            SeaOrmTranslationRewriter::new(db.clone()),
        ));
        service.after_migration(0).await.unwrap();
        let left: Vec<String> = SeaOrmWikiRepo::new(db)
            .entries(1)
            .await
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(left, ["Lin"]);
    }
}
