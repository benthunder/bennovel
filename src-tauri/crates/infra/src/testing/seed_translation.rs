use crate::entities::segment;
use sea_orm::ActiveValue::Set;
use sea_orm::{DatabaseConnection, EntityTrait};

/// Adds a Vietnamese ("vi", style "natural") text block of `sentences` to chapter `chapter_id`.
pub async fn seed_translation(
    db: &DatabaseConnection,
    chapter_id: i64,
    position: i64,
    sentences: &[&str],
) {
    let row = segment::ActiveModel {
        chapter_id: Set(chapter_id),
        lang: Set("vi".into()),
        style: Set("natural".into()),
        position: Set(position),
        r#type: Set("text".into()),
        content: Set(serde_json::to_string(sentences).expect("json")),
        ..Default::default()
    };
    segment::Entity::insert(row)
        .exec_without_returning(db)
        .await
        .expect("seed translation");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn adds_one_translated_block() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        seed_translation(&db, 1, 0, &["Chào."]).await;
        let rows = segment::Entity::find().all(&db).await.unwrap();
        assert_eq!(
            (rows[0].lang.as_str(), rows[0].style.as_str()),
            ("vi", "natural")
        );
    }
}
