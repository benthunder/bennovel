use serde::Serialize;

/// `wiki-updated`: the wiki learned from a book's kept facts.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiUpdatedEvent {
    pub user: String,
    pub novel_id: i64,
    pub changes: usize,
}
