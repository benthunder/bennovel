use super::originals_dir;
use bennovel_book_files::{detect, BookError, BookFormat, OpenCtx};
use bennovel_core::modules::books::{OriginalFiles, StagedOriginal};
use bennovel_core::shared::AppError;
use std::fs::File;
use std::path::PathBuf;

/// `OriginalFiles` on disk, next to the library file (`originals_dir`).
pub struct FsOriginalFiles {
    db_path: PathBuf,
}

impl FsOriginalFiles {
    pub fn new(db_path: PathBuf) -> Self {
        Self { db_path }
    }

    /// PDF and DjVu pages are shown as pictures, which needs the file itself: such a
    /// book is copied next to the library first and imported from the copy. Returns
    /// the file to import from, its context and, when copied, the copy.
    pub fn stage(
        &self,
        mut file: File,
        mut ctx: OpenCtx,
    ) -> Result<(File, OpenCtx, Option<StagedOriginal>), BookError> {
        use std::io::{Read, Seek, SeekFrom};
        let mut head = Vec::new();
        (&mut file).take(4096).read_to_end(&mut head)?;
        file.seek(SeekFrom::Start(0))?;
        let ext = match detect(&ctx.extension(), &head)? {
            BookFormat::Pdf => "pdf",
            BookFormat::Djvu => "djvu",
            _ => return Ok((file, ctx, None)),
        };
        let dir = originals_dir(&self.db_path);
        std::fs::create_dir_all(&dir)?;
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let tmp = dir.join(format!("importing-{millis}.{ext}"));
        std::io::copy(&mut file, &mut File::create(&tmp)?)?;
        ctx.path = Some(tmp.clone());
        let staged = StagedOriginal {
            path: tmp.to_string_lossy().into_owned(),
            ext: ext.into(),
        };
        Ok((File::open(&tmp)?, ctx, Some(staged)))
    }
}

impl OriginalFiles for FsOriginalFiles {
    fn remove(&self, novel_id: i64) {
        if let Some(file) = crate::modules::books::original_file(&self.db_path, novel_id) {
            // why: a missing or locked original must not stop the book's removal.
            let _ = std::fs::remove_file(file);
        }
    }

    fn keep(&self, staged: &StagedOriginal, novel_id: i64) -> Result<(), AppError> {
        let kept = originals_dir(&self.db_path).join(format!("{novel_id}.{}", staged.ext));
        std::fs::rename(&staged.path, kept).map_err(|e| AppError::Other(e.to_string()))
    }

    fn discard(&self, staged: &StagedOriginal) {
        let _ = std::fs::remove_file(&staged.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_the_kept_original_only() {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("originals-{}", std::process::id()));
        let db_path = dir.join("me.sqlite3");
        let originals = crate::modules::books::originals_dir(&db_path);
        std::fs::create_dir_all(&originals).unwrap();
        std::fs::write(originals.join("7.pdf"), b"x").unwrap();
        std::fs::write(originals.join("8.pdf"), b"x").unwrap();
        let files = FsOriginalFiles::new(db_path);
        files.remove(7);
        files.remove(99);
        assert!(!originals.join("7.pdf").exists());
        assert!(originals.join("8.pdf").exists());
    }

    fn ctx(name: &str) -> OpenCtx {
        OpenCtx {
            name: name.into(),
            path: None,
            cache_dir: bennovel_book_files::testing::test_dir(),
            pdfium_dirs: vec![],
        }
    }

    #[test]
    fn a_pdf_is_staged_then_kept_under_the_books_id() {
        let dir =
            bennovel_book_files::testing::test_dir().join(format!("staged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picked = dir.join("picked.pdf");
        std::fs::write(&picked, b"%PDF-1.7 x").unwrap();
        let files = FsOriginalFiles::new(dir.join("me.sqlite3"));
        let (_, ctx, staged) = files
            .stage(File::open(&picked).unwrap(), ctx("picked.pdf"))
            .unwrap();
        let staged = staged.unwrap();
        assert_eq!(
            ctx.path.as_deref(),
            Some(std::path::Path::new(&staged.path))
        );
        files.keep(&staged, 5).unwrap();
        let kept = originals_dir(&dir.join("me.sqlite3")).join("5.pdf");
        assert_eq!(std::fs::read(kept).unwrap(), b"%PDF-1.7 x");
    }

    #[test]
    fn text_books_are_not_staged() {
        let dir = bennovel_book_files::testing::test_dir()
            .join(format!("not-staged-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let picked = dir.join("a.txt");
        std::fs::write(&picked, "Chương 1").unwrap();
        let files = FsOriginalFiles::new(dir.join("me.sqlite3"));
        let (_, _, staged) = files
            .stage(File::open(&picked).unwrap(), ctx("a.txt"))
            .unwrap();
        assert!(staged.is_none());
    }
}
