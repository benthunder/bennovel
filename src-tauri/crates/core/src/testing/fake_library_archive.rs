use crate::modules::backup::LibraryArchive;
use crate::shared::AppError;
use std::io::{Read, Write};

const MAGIC: &str = "fake-backup\n";

/// `LibraryArchive` whose "backup" is a magic line plus the settings; anything else
/// fails to unpack.
#[derive(Default)]
pub struct FakeLibraryArchive;

impl LibraryArchive for FakeLibraryArchive {
    fn pack(&self, settings: Option<&str>, out: &mut dyn Write) -> Result<u64, AppError> {
        let body = format!("{MAGIC}{}", settings.unwrap_or_default());
        out.write_all(body.as_bytes())
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(body.len() as u64)
    }

    fn unpack(&self, input: &mut dyn Read) -> Result<Option<String>, AppError> {
        let mut body = String::new();
        input
            .read_to_string(&mut body)
            .map_err(|e| AppError::Other(e.to_string()))?;
        let settings = body
            .strip_prefix(MAGIC)
            .ok_or_else(|| AppError::Invalid("not a backup".into()))?;
        Ok(Some(settings.to_string()).filter(|s| !s.is_empty()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_a_magic_line_and_the_settings() {
        let mut out = Vec::new();
        let size = FakeLibraryArchive.pack(Some("x"), &mut out).unwrap();
        assert_eq!(out, format!("{MAGIC}x").into_bytes());
        assert_eq!(size, out.len() as u64);
    }
}
