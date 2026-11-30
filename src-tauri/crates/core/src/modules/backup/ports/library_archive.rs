use crate::shared::AppError;
use std::io::{Read, Write};

/// Outbound port: packs the library (with the app's settings and kept originals) into
/// one stream, and replaces the library with one. Blocking: run it off the async runtime.
pub trait LibraryArchive: Send + Sync {
    /// Writes a backup to `out` with the app's `settings` (JSON); returns its size.
    fn pack(&self, settings: Option<&str>, out: &mut dyn Write) -> Result<u64, AppError>;

    /// Replaces the library with the backup read from `input`; returns the settings it kept.
    fn unpack(&self, input: &mut dyn Read) -> Result<Option<String>, AppError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeLibraryArchive;

    #[test]
    fn the_shared_fake_round_trips() {
        let archive = FakeLibraryArchive::default();
        let mut file = Vec::new();
        archive.pack(Some("{}"), &mut file).unwrap();
        assert_eq!(
            archive.unpack(&mut file.as_slice()).unwrap().as_deref(),
            Some("{}")
        );
    }
}
