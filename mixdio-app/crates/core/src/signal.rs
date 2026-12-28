// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2025-2026 Tremors and contributors

//! A way to wake the interface from any thread, so that it can sleep until something happens.

use std::{
    future::poll_fn,
    pin::pin,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    task::{Poll, Waker},
};

#[derive(Default)]
struct Shared {
    raised: AtomicBool,
    waiting: Mutex<Option<Waker>>,
}

/// Raised by many, awaited by one. Raising it twice before it is noticed counts once.
#[derive(Clone, Default)]
pub struct Signal(Arc<Shared>);

impl Signal {
    pub fn raise(&self) {
        if self.0.raised.swap(true, Ordering::AcqRel) {
            return;
        }
        let waiting = self.waiting().take();
        if let Some(waker) = waiting {
            waker.wake();
        }
    }

    fn waiting(&self) -> std::sync::MutexGuard<'_, Option<Waker>> {
        self.0
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Wait until the signal is raised, or until `timeout` is over.
    pub async fn raised_or(&self, timeout: impl Future<Output = ()>) {
        let mut timeout = pin!(timeout);
        poll_fn(|context| {
            *self.waiting() = Some(context.waker().clone());
            if self.0.raised.swap(false, Ordering::AcqRel)
                || timeout.as_mut().poll(context).is_ready()
            {
                return Poll::Ready(());
            }
            Poll::Pending
        })
        .await;
    }

    /// A channel whose messages raise this signal.
    pub fn channel<T>(&self) -> (Sender<T>, mpsc::Receiver<T>) {
        let (messages, receiver) = mpsc::channel();
        let sender = Sender {
            messages,
            signal: self.clone(),
        };
        (sender, receiver)
    }
}

pub struct Sender<T> {
    messages: mpsc::Sender<T>,
    signal: Signal,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self {
            messages: self.messages.clone(),
            signal: self.signal.clone(),
        }
    }
}

impl<T> Sender<T> {
    pub fn send(&self, message: T) -> Result<(), mpsc::SendError<T>> {
        self.messages.send(message)?;
        self.signal.raise();
        Ok(())
    }

    /// Send something that can wait until the receiver looks for another reason.
    pub fn send_quietly(&self, message: T) -> Result<(), mpsc::SendError<T>> {
        self.messages.send(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        future::{pending, ready},
        task::Context,
        thread::Thread,
    };

    struct Unpark(Thread);

    impl std::task::Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    fn block_on(future: impl Future<Output = ()>) {
        let waker = Arc::new(Unpark(std::thread::current())).into();
        let mut future = pin!(future);
        while future
            .as_mut()
            .poll(&mut Context::from_waker(&waker))
            .is_pending()
        {
            std::thread::park();
        }
    }

    #[test]
    fn a_message_from_another_thread_ends_the_wait() {
        let signal = Signal::default();
        let (sender, receiver) = signal.channel();
        let other = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            sender.send(1).unwrap();
            sender.send_quietly(2).unwrap();
        });
        block_on(signal.raised_or(pending()));
        assert_eq!(receiver.recv(), Ok(1));
        other.join().unwrap();
        assert_eq!(receiver.recv(), Ok(2));
        // Nothing raised it again, so only the time can end this one.
        block_on(signal.raised_or(ready(())));
    }

    #[test]
    fn raising_before_waiting_is_not_missed() {
        let signal = Signal::default();
        signal.raise();
        signal.raise();
        block_on(signal.raised_or(pending()));
    }
}
