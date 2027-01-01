//! One job on its own thread, collected without blocking the interface.

use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

/// Analysis walks trees iteratively, but parsers deserve a generous stack.
const STACK: usize = 16 * 1024 * 1024;

/// Dropping a task cancels it: its result is discarded when it ends.
pub struct Task<T>(Receiver<T>);

impl<T: Send + 'static> Task<T> {
    /// `done` runs on the thread after the result is ready, to wake the caller.
    pub fn spawn(
        job: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce() + Send + 'static,
    ) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("analysis".into())
            .stack_size(STACK)
            .spawn(move || {
                // Nobody listens if the task was dropped.
                let _ = sender.send(job());
                done();
            })?;
        Ok(Self(receiver))
    }

    /// `None` while running; `Some(None)` if the job died without a result.
    pub fn poll(&self) -> Option<Option<T>> {
        match self.0.try_recv() {
            Ok(value) => Some(Some(value)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }

    /// Blocks until the job ends.
    pub fn wait(&self) -> Option<T> {
        self.0.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivers_the_result_or_reports_a_dead_job() {
        let task = Task::spawn(|| 7, || {}).unwrap();
        assert_eq!(task.wait(), Some(7));
        let dead: Task<u8> = Task::spawn(|| panic!("expected"), || {}).unwrap();
        assert_eq!(dead.wait(), None);
    }
}
