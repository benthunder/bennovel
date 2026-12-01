use super::{WikiBookSettings, WikiEntryStore, WikiMergeStore, WikiReader, WikiRelationStore};

/// Outbound port: where book wikis are stored, every part of it. Removed rows stay,
/// for sync. A use case that needs only some of it takes those parts instead.
pub trait WikiRepo:
    WikiReader + WikiEntryStore + WikiRelationStore + WikiMergeStore + WikiBookSettings
{
}

impl<T: WikiReader + WikiEntryStore + WikiRelationStore + WikiMergeStore + WikiBookSettings>
    WikiRepo for T
{
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWikiRepo;

    fn assert_port<T: WikiRepo>(_: &T) {}

    #[test]
    fn the_shared_fake_implements_the_port() {
        assert_port(&FakeWikiRepo::default());
    }
}
