/// Outbound port: the kept original files of imported books (PDF/DjVu pages).
pub trait OriginalFiles: Send + Sync {
    /// Removes book `novel_id`'s original, if one was kept.
    fn remove(&self, novel_id: i64);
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
