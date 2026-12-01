use crate::modules::genre_terms::create_tables;
use bennovel_core::modules::genre_terms::GenreData;
use sea_orm::DatabaseConnection;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A small set of genre term files.
pub const GENRE_DATA: GenreData = GenreData {
    version: "7\n",
    sources: &[
        (
            "wuxia",
            "wuxia/terms.tsv",
            "term\tvi\n师兄\tsư huynh\nVo Dang Tong\tVõ Đang phái\n师兄\tsư ca\n",
        ),
        (
            "global",
            "global/places.tsv",
            "kind\tvi\tzh\tconvert\nplace\tTứ Xuyên\t四川\tTu Xuyen\n",
        ),
    ],
    suffixes: (
        "global/org-suffixes.tsv",
        "vi\ten\tzh\tko\tja\tmeaning\nphái\tSect\t派\t파\t派\tmột môn phái\n",
    ),
};

/// A path for a genre terms file of its own, not yet written.
pub fn genre_terms_path() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join("bennovel-infra-tests");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("genre-terms-{}-{n}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// A fresh, empty genre terms file with its tables, open for writing.
pub async fn genre_terms_db() -> DatabaseConnection {
    let db = crate::connect(&genre_terms_path())
        .await
        .expect("genre terms db");
    create_tables(&db).await.expect("tables");
    db
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_reads() {
        assert_eq!(GENRE_DATA.rows().unwrap().len(), 5);
    }
}
