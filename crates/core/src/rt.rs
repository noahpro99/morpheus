//! The async runtime underneath: Tokio on desktops and phones. Core and UI
//! code use these instead of `tokio::` directly.

use std::future::Future;

pub use std::time::{Duration, SystemTime, UNIX_EPOCH};
pub use tokio::task::{AbortHandle, JoinError, JoinHandle};
pub use tokio::time::{Instant, error::Elapsed, timeout};

/// `Send`, for what crosses threads.
pub trait MaybeSend: Send {}
impl<T: Send + ?Sized> MaybeSend for T {}

/// `Sync`, for what crosses threads.
pub trait MaybeSync: Sync {}
impl<T: Sync + ?Sized> MaybeSync for T {}

/// A boxed `Send` future.
pub type BoxFuture<'a, T> = futures_util::future::BoxFuture<'a, T>;

/// A boxed `Send` stream.
pub type BoxStream<'a, T> = futures_util::stream::BoxStream<'a, T>;

/// Box a future as [`BoxFuture`].
pub fn boxed<'a, F: Future + MaybeSend + 'a>(fut: F) -> BoxFuture<'a, F::Output> {
    Box::pin(fut)
}

/// Box a stream as [`BoxStream`].
pub fn boxed_stream<'a, S: futures_util::Stream + MaybeSend + 'a>(
    stream: S,
) -> BoxStream<'a, S::Item> {
    Box::pin(stream)
}

pub async fn sleep(duration: Duration) {
    tokio::time::sleep(duration).await;
}

/// Run a task in the background (on the current Tokio runtime).
pub fn spawn<F>(fut: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    tokio::spawn(fut)
}

/// Run blocking work (disk, the keyring) off the async threads.
pub async fn spawn_blocking<T, F>(work: F) -> Result<T, JoinError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(work).await
}
