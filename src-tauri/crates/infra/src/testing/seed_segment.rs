use crate::entities::segment;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// Adds an original ("en", no style) text block of `sentences` to chapter `chapter_id`.
pub async fn seed_segment(
    db: &DatabaseConnection,
    chapter_id: i64,
    position: i64,
    sentences: &[&str],
) {
    let row = segment::ActiveModel {
        chapter_id: Set(chapter_id),
        lang: Set("en".into()),
        style: Set(String::new()),
        position: Set(position),
        r#type: Set("text".into()),
        content: Set(serde_json::to_string(sentences).expect("json")),
        ..Default::default()
    };
    segment::Entity::insert(row)
        .exec_without_returning(db)
        .await
        .expect("seed segment");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn adds_one_block() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        seed_segment(&db, 1, 0, &["Hi."]).await;
        let rows = segment::Entity::find().all(&db).await.unwrap();
        assert_eq!(rows[0].content, r#"["Hi."]"#);
    }
}
