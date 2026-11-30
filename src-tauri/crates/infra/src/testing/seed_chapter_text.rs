use crate::entities::chapter_translation;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// Adds chapter `chapter_id`'s text row in `lang`: an AI one when `style` is set (in
/// `state`), else the original. Its title is "T <lang>"; its blocks go in segments.
pub async fn seed_chapter_text(
    db: &DatabaseConnection,
    chapter_id: i64,
    lang: &str,
    style: Option<&str>,
    state: &str,
) {
    let row = chapter_translation::ActiveModel {
        chapter_id: Set(chapter_id),
        lang: Set(lang.into()),
        style: Set(style.map(str::to_string)),
        source: Set(if style.is_some() { "ai" } else { "original" }.into()),
        state: Set(state.into()),
        title: Set(format!("T {lang}")),
        content: Set(String::new()),
        word_count: Set(0),
        model: Set(style.map(|_| "m".to_string())),
        created_at: Set(String::new()),
        updated_at: Set(format!("2026-01-0{chapter_id}")),
        ..Default::default()
    };
    chapter_translation::Entity::insert(row)
        .exec_without_returning(db)
        .await
        .expect("seed chapter text");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn adds_an_ai_text_with_its_style() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        seed_chapter_text(&db, 1, "vi", Some("natural"), "draft").await;
        let row = chapter_translation::Entity::find()
            .one(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((row.source.as_str(), row.state.as_str()), ("ai", "draft"));
    }
}
