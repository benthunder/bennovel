use crate::entities::chapter;
use sea_orm::sea_query::{Expr, ExprTrait, IntoColumnRef, Query};

/// The number a book shows for chapter `first_chapter` of `novel_id` as a decimal (a
/// correlated subquery on `chapters.number_major`/`number_minor`: 1 and 2 are 1.2),
/// null when it shows none.
pub fn chapter_shown(novel_id: impl IntoColumnRef, first_chapter: impl IntoColumnRef) -> Expr {
    let q = Query::select()
        // why: SeaORM has no expression for "minor as the digits after the point".
        .expr(Expr::cust(
            r#""chapters"."number_major" + "chapters"."number_minor" * 1.0 / (case when "chapters"."number_minor" < 10 then 10 when "chapters"."number_minor" < 100 then 100 else 1000 end)"#,
        ))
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
    fn reads_the_shown_number_of_that_chapter() {
        let sql = Query::select()
            .expr(chapter_shown(
                (wiki_entry::Entity, wiki_entry::Column::NovelId),
                (wiki_entry::Entity, wiki_entry::Column::FirstChapter),
            ))
            .to_string(SqliteQueryBuilder);
        assert!(
            sql.contains(r#"SELECT "chapters"."number_major" + "#),
            "{sql}"
        );
        assert!(
            sql.contains(r#""chapters"."number" = "wiki_entries"."first_chapter""#),
            "{sql}"
        );
    }
}
