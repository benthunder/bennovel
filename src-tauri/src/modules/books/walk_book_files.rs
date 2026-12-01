use bennovel_core::modules::books::is_book_file;
use std::path::{Path, PathBuf};

/// Collects the book files in `dir` and, recursively, its subfolders. Hidden entries
/// and symbolic links (which could loop) are skipped.
pub fn walk_book_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            walk_book_files(&entry.path(), out)?;
        } else if kind.is_file() && is_book_file(&name) {
            out.push(entry.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_book_files_in_subfolders_and_skips_hidden_ones() {
        let root =
            bennovel_book_files::testing::test_dir().join(format!("walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in [
            "Quyển 2/Chương 1.txt",
            "Mở đầu.txt",
            "Quyển 2/ghi chú.jpg",
            ".an/Chương 9.txt",
        ] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let mut found = Vec::new();
        walk_book_files(&root, &mut found).unwrap();
        found.sort();
        assert_eq!(
            found,
            [root.join("Mở đầu.txt"), root.join("Quyển 2/Chương 1.txt")]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
