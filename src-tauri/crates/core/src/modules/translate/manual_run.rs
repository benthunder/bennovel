use super::Manual;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// A chapter from the reader with the flag that stops it.
pub(super) struct ManualRun {
    pub info: Manual,
    pub stop: Arc<AtomicBool>,
}
