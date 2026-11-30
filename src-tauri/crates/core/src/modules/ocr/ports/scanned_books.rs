use super::ScanSource;

/// Outbound port: the kept originals of imported books.
pub trait ScannedBooks: Send + Sync {
    /// The books with a kept original.
    fn kept(&self) -> Vec<i64>;

    /// Book `novel_id`'s original, opened; None when it is gone or cannot be read.
    fn open(&self, novel_id: i64) -> Option<Box<dyn ScanSource>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeScannedBooks;

    #[test]
    fn the_shared_fake_implements_the_port() {
        let books = FakeScannedBooks::default().with(7, vec![[1, 1]], &[]);
        assert_eq!(books.kept(), vec![7]);
        assert!(books.open(7).is_some());
        assert!(books.open(8).is_none());
    }
}
