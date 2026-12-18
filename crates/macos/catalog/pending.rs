//! Independent deadline and reply channel for each asynchronous catalog query.

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

/// Each request has a private one-shot channel. A timeout or an early exit
/// drops the receiver, so no pending result can leak into another session.
pub struct Pending<T> {
    receiver: Receiver<Result<T, String>>,
    began: Instant,
}

impl<T: Send + 'static> Pending<T> {
    const BUDGET: Duration = Duration::from_millis(180);

    /// Start a single high-priority query while the main thread prepares the panel.
    pub fn request(job: impl FnOnce() -> Result<T, String> + Send + 'static) -> Self {
        let began = Instant::now();
        let (sender, receiver) = mpsc::sync_channel(1);
        let qos = GlobalQueueIdentifier::QualityOfService(DispatchQoS::UserInteractive);
        DispatchQueue::global_queue(qos).exec_async(move || {
            let _ = sender.send(job());
        });
        Self { receiver, began }
    }

    /// Wait at most the remaining time budget for this reply.
    pub fn collect(self) -> Result<T, String> {
        let remaining = Self::BUDGET.saturating_sub(self.began.elapsed());
        self.receiver
            .recv_timeout(remaining)
            .map_err(|err| match err {
                mpsc::RecvTimeoutError::Timeout => "Pencere listesi zamanında alınamadı.",
                mpsc::RecvTimeoutError::Disconnected => "Pencere listesi alınamadı.",
            })?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use alttab_core::Window;

    #[test]
    fn expired_request_never_writes_into_the_next_opening() -> Result<(), &'static str> {
        let (late, receiver) = mpsc::sync_channel(1);
        let began = Instant::now()
            .checked_sub(Pending::<Vec<Window>>::BUDGET)
            .ok_or("clock")?;
        let old = Pending::<Vec<Window>> { receiver, began };
        assert!(old.collect().is_err());
        assert!(late.send(Ok(Vec::new())).is_err());

        // If focus took longer than the budget, an already completed result
        // can still be consumed without waiting.
        let (current, receiver) = mpsc::sync_channel(1);
        current.send(Ok(Vec::new())).map_err(|_| "send")?;
        let pending = Pending::<Vec<Window>> { receiver, began };
        assert!(pending.collect().is_ok_and(|windows| windows.is_empty()));
        Ok(())
    }

    #[test]
    fn failed_snapshot_is_never_treated_as_an_empty_desktop() -> Result<(), &'static str> {
        let (sender, receiver) = mpsc::sync_channel(1);
        sender
            .send(Err("snapshot error".into()))
            .map_err(|_| "send")?;
        let pending = Pending::<Vec<Window>> {
            receiver,
            began: Instant::now(),
        };
        assert_eq!(pending.collect().err().as_deref(), Some("snapshot error"));
        let (sender, receiver) = mpsc::sync_channel(1);
        drop(sender);
        assert!(
            Pending::<Vec<Window>> {
                receiver,
                began: Instant::now()
            }
            .collect()
            .is_err()
        );
        Ok(())
    }
}
