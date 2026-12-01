use std::path::PathBuf;

/// A path for a new library file named after `name`, with nothing left there from before.
pub fn temp_library(name: &str) -> PathBuf {
    let dir = bennovel_book_files::testing::test_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}-{}.sqlite3", std::process::id()));
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", path.display()));
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_not_there_yet() {
        assert!(!temp_library("temp-library").exists());
    }
}
