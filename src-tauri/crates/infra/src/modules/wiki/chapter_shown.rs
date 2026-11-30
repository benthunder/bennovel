use crate::entities::chapter;
use sea_orm::sea_query::{Expr, ExprTrait, IntoColumnRef, Query};

/// The number a book shows for chapter `first_chapter` of `novel_id` (a correlated
/// subquery on `chapters.display_number`), null when it shows none.
pub fn chapter_shown(novel_id: impl IntoColumnRef, first_chapter: impl IntoColumnRef) -> Expr {
    let q = Query::select()
        .column((chapter::Entity, chapter::Column::DisplayNumber))
        .from(chapter::Entity)
        .and_where(Expr::col((chapter::Entity, chapter::Column::NovelId)).equals(novel_id))
        .and_where(Expr::col((chapter::Entity, chapter::Column::Number)).equals(first_chapter))
        .to_owned();
    Expr::SubQuery(None, Box::new(q.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::wiki_entry;
    use sea_orm::sea_query::SqliteQueryBuilder;

    #[test]
    fn reads_the_display_number_of_that_chapter() {
        let sql = Query::select()
            .expr(chapter_shown(
                (wiki_entry::Entity, wiki_entry::Column::NovelId),
                (wiki_entry::Entity, wiki_entry::Column::FirstChapter),
            ))
            .to_string(SqliteQueryBuilder);
        assert!(
            sql.contains(r#"SELECT "chapters"."display_number" FROM "chapters""#),
            "{sql}"
        );
        assert!(
            sql.contains(r#""chapters"."number" = "wiki_entries"."first_chapter""#),
            "{sql}"
        );
    }
}
