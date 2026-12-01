use crate::modules::books::StagedOriginal;
use crate::shared::AppError;

/// Outbound port: the kept original files of imported books (PDF/DjVu pages).
pub trait OriginalFiles: Send + Sync {
    /// Removes book `novel_id`'s original, if one was kept.
    fn remove(&self, novel_id: i64);

    /// Makes `staged` the original of the newly imported book `novel_id`.
    fn keep(&self, staged: &StagedOriginal, novel_id: i64) -> Result<(), AppError>;

    /// Drops a copy whose import failed.
    fn discard(&self, staged: &StagedOriginal);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeOriginalFiles;

    #[test]
    fn the_shared_fake_records_removals() {
        let files = FakeOriginalFiles::default();
        files.remove(3);
        assert_eq!(files.removed(), vec![3]);
    }
}
