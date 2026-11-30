use crate::db_err;
use crate::entities::segment;
use bennovel_core::modules::translate::ChapterVersion;
use bennovel_core::shared::block::segment_of;
use bennovel_core::shared::AppError;
use sea_orm::sea_query::OnConflict;
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, ConnectionTrait, EntityTrait, QueryFilter};

/// The segments of one version of a chapter.
fn segments_of(at: &ChapterVersion) -> sea_orm::DeleteMany<segment::Entity> {
    segment::Entity::delete_many()
        .filter(segment::Column::ChapterId.eq(at.chapter_id))
        .filter(segment::Column::Lang.eq(&at.lang))
        .filter(segment::Column::Style.eq(&at.style))
}

/// Writes `blocks` as the segments at positions `start..`, replacing those there; an
/// empty block leaves no segment at its position.
pub async fn put_blocks(
    db: &impl ConnectionTrait,
    at: &ChapterVersion,
    start: usize,
    blocks: &[String],
) -> Result<(), AppError> {
    for (k, block) in blocks.iter().enumerate() {
        let position = (start + k) as i64;
        let Some((kind, content)) = segment_of(block) else {
            segments_of(at)
                .filter(segment::Column::Position.eq(position))
                .exec(db)
                .await
                .map_err(db_err)?;
            continue;
        };
        let row = segment::ActiveModel {
            chapter_id: Set(at.chapter_id),
            lang: Set(at.lang.clone()),
            style: Set(at.style.clone()),
            position: Set(position),
            r#type: Set(kind.to_string()),
            content: Set(content),
            ..Default::default()
        };
        let upsert = OnConflict::columns([
            segment::Column::ChapterId,
            segment::Column::Lang,
            segment::Column::Style,
            segment::Column::Position,
        ])
        .update_columns([segment::Column::Type, segment::Column::Content])
        .to_owned();
        segment::Entity::insert(row)
            .on_conflict(upsert)
            .exec_without_returning(db)
            .await
            .map_err(db_err)?;
    }
    Ok(())
}

/// Makes `blocks` the whole text of one version of a chapter: one segment per block,
/// at its index.
pub async fn write_blocks(
    db: &impl ConnectionTrait,
    at: &ChapterVersion,
    blocks: &[String],
) -> Result<(), AppError> {
    segments_of(at).exec(db).await.map_err(db_err)?;
    put_blocks(db, at, 0, blocks).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{seed_book, seed_chapters, test_db};

    #[tokio::test]
    async fn writes_a_version_over_and_leaves_no_row_for_an_empty_block() {
        let db = test_db().await;
        seed_book(&db, 1, "k1").await;
        seed_chapters(&db, 1, 1).await;
        let at = ChapterVersion {
            chapter_id: 1,
            lang: "en".into(),
            style: String::new(),
        };
        write_blocks(&db, &at, &["A.".into(), "B.".into(), "C.".into()])
            .await
            .unwrap();
        write_blocks(&db, &at, &["X.".into()]).await.unwrap();
        put_blocks(&db, &at, 2, &["Z.".into(), String::new()])
            .await
            .unwrap();
        let rows = segment::Entity::find().all(&db).await.unwrap();
        let got: Vec<_> = rows
            .iter()
            .map(|r| (r.position, r.content.as_str()))
            .collect();
        assert_eq!(got, vec![(0, r#"["X."]"#), (2, r#"["Z."]"#)]);
    }
}
