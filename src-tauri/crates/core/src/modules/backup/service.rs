use super::LibraryArchive;
use crate::shared::AppError;
use std::io::{Read, Write};

/// Use cases of backups; knows nothing about Tauri, SQLite or where the file goes.
pub struct BackupService<A: LibraryArchive> {
    archive: A,
}

impl<A: LibraryArchive> BackupService<A> {
    pub fn new(archive: A) -> Self {
        Self { archive }
    }

    /// Writes a backup of the library and the app's `settings` (JSON); returns its size.
    pub fn backup(&self, settings: Option<&str>, out: &mut dyn Write) -> Result<u64, AppError> {
        let settings = settings.filter(|s| !s.trim().is_empty());
        self.archive.pack(settings, out)
    }

    /// Brings a backup back as it was; returns the app's settings it kept, to apply.
    pub fn restore(&self, input: &mut dyn Read) -> Result<Option<String>, AppError> {
        self.archive.unpack(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeLibraryArchive;

    #[test]
    fn a_backup_restores_with_its_settings() {
        let service = BackupService::new(FakeLibraryArchive::default());
        let mut file = Vec::new();
        service.backup(Some(r#"{"lang":"vi"}"#), &mut file).unwrap();
        let settings = service.restore(&mut file.as_slice()).unwrap();
        assert_eq!(settings.as_deref(), Some(r#"{"lang":"vi"}"#));
    }

    #[test]
    fn blank_settings_are_not_kept() {
        let service = BackupService::new(FakeLibraryArchive::default());
        let mut file = Vec::new();
        service.backup(Some("  "), &mut file).unwrap();
        assert_eq!(service.restore(&mut file.as_slice()).unwrap(), None);
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let service = BackupService::new(FakeLibraryArchive::default());
        assert!(service.restore(&mut "junk".as_bytes()).is_err());
    }
}
