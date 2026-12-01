use std::future::Future;
use std::pin::Pin;

/// A boxed `Send` future, so `Tool` and `Step` stay usable as trait objects.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
