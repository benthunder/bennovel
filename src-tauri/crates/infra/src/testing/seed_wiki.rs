use crate::entities::{wiki_entry, wiki_note, wiki_relation};
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// A live character entry `uid` named `name` in book `novel_id`, described in vi.
pub fn wiki_entry_row(
    novel_id: i64,
    uid: &str,
    name: &str,
    first_chapter: Option<i64>,
) -> wiki_entry::ActiveModel {
    wiki_entry::ActiveModel {
        uid: Set(uid.into()),
        novel_id: Set(novel_id),
        kind: Set("character".into()),
        name: Set(name.into()),
        names: Set(r#"{"vi":"Lâm"}"#.into()),
        aliases: Set(r#"["Lin Er"]"#.into()),
        summary: Set(String::new()),
        summaries: Set(format!(r#"{{"vi":"about {uid}"}}"#)),
        rank: Set(None),
        first_chapter: Set(first_chapter),
        source: Set("ai".into()),
        deleted: Set(false),
        updated_at: Set(1),
        meta: Set(r#"{"level":"Kim Đan"}"#.into()),
        blocked: Set("[]".into()),
        lang_source: Set(String::new()),
        ..Default::default()
    }
}

pub async fn seed_wiki_entry(
    db: &DatabaseConnection,
    novel_id: i64,
    uid: &str,
    name: &str,
    first_chapter: Option<i64>,
) {
    wiki_entry::Entity::insert(wiki_entry_row(novel_id, uid, name, first_chapter))
        .exec_without_returning(db)
        .await
        .expect("seed wiki entry");
}

/// A live "friend_of" relation `uid` from `from` to `to`.
pub async fn seed_wiki_relation(
    db: &DatabaseConnection,
    novel_id: i64,
    uid: &str,
    from: &str,
    to: &str,
    first_chapter: Option<i64>,
) {
    let row = wiki_relation::ActiveModel {
        uid: Set(uid.into()),
        novel_id: Set(novel_id),
        from_uid: Set(from.into()),
        to_uid: Set(to.into()),
        kind: Set("friend_of".into()),
        note: Set(String::new()),
        first_chapter: Set(first_chapter),
        deleted: Set(false),
        updated_at: Set(1),
        labels: Set("{}".into()),
        embedding: Set(None),
        model: Set(None),
        ..Default::default()
    };
    wiki_relation::Entity::insert(row)
        .exec_without_returning(db)
        .await
        .expect("seed wiki relation");
}

pub async fn seed_wiki_note(
    db: &DatabaseConnection,
    entry_uid: &str,
    lang: &str,
    chapter: i64,
    summary: &str,
) {
    let row = wiki_note::ActiveModel {
        entry_uid: Set(entry_uid.into()),
        lang: Set(lang.into()),
        chapter: Set(chapter),
        summary: Set(summary.into()),
    };
    wiki_note::Entity::insert(row)
        .exec_without_returning(db)
        .await
        .expect("seed wiki note");
}
