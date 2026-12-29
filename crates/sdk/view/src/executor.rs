//! A local executor: futures are polled only after their waker fires, each under the press that
//! started it.
use crate::host::{Host, Press};
use futures::channel::oneshot;
use futures::future::{AbortHandle, Abortable, LocalBoxFuture};
use std::future::Future;
use std::pin::Pin;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::task::{Context, Poll, Wake, Waker};

/// A spawned future. Keep it to await its result; drop cancels, detach continues.
#[must_use]
pub struct Task<R> {
    result: oneshot::Receiver<R>,
    abort: AbortHandle,
    detached: bool,
}
impl<R> Task<R> {
    pub fn detach(mut self) {
        self.detached = true;
    }
}
impl<R> Future for Task<R> {
    type Output = R;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<R> {
        Pin::new(&mut self.result)
            .poll(cx)
            .map(|result| result.expect("task executor released"))
    }
}
impl<R> Drop for Task<R> {
    fn drop(&mut self) {
        if !self.detached {
            self.abort.abort();
        }
    }
}
impl<R> std::fmt::Debug for Task<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Task")
    }
}
pub(crate) struct Running {
    future: LocalBoxFuture<'static, ()>,
    press: Option<Press>,
    woken: Arc<Woken>,
    woke_itself: bool,
    done: bool,
}
#[cfg(test)]
impl Running {
    pub(crate) fn size(&self) -> usize {
        size_of_val(&*self.future)
    }
}
struct Woken(AtomicBool);
impl Wake for Woken {
    fn wake(self: Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
    fn wake_by_ref(self: &Arc<Self>) {
        self.0.store(true, Ordering::SeqCst);
    }
}
pub(crate) fn task<R: 'static>(
    future: impl Future<Output = R> + 'static,
    press: Option<Press>,
) -> (Task<R>, Running) {
    let (sender, result) = oneshot::channel();
    let (abort, registration) = AbortHandle::new_pair();
    let future = async move {
        let _ = Abortable::new(
            async move {
                let _ = sender.send(future.await);
            },
            registration,
        )
        .await;
    };
    (
        Task {
            result,
            abort,
            detached: false,
        },
        Running {
            future: Box::pin(future),
            press,
            woken: Arc::new(Woken(AtomicBool::new(true))),
            woke_itself: false,
            done: false,
        },
    )
}
pub(crate) fn ready(tasks: &[Running]) -> bool {
    tasks.iter().any(|task| task.woken.0.load(Ordering::SeqCst))
}
pub(crate) fn due(tasks: &[Running]) -> bool {
    (tasks.iter()).any(|task| !task.woke_itself && task.woken.0.load(Ordering::SeqCst))
}
pub(crate) fn begin_tick(tasks: &mut [Running]) {
    for task in tasks {
        task.woke_itself = false;
    }
}

pub(crate) fn poll(tasks: &mut Vec<Running>, host: &Host) {
    loop {
        let mut polled = false;
        let mut finished = false;
        for task in tasks.iter_mut() {
            let due = !task.woke_itself && task.woken.0.swap(false, Ordering::SeqCst);
            if !due {
                continue;
            }
            polled = true;
            let waker = Waker::from(task.woken.clone());
            let mut turn = Context::from_waker(&waker);
            match host.under(task.press.clone(), || task.future.as_mut().poll(&mut turn)) {
                Poll::Ready(()) => {
                    task.done = true;
                    finished = true;
                }
                Poll::Pending => task.woke_itself = task.woken.0.load(Ordering::SeqCst),
            }
        }
        if finished {
            tasks.retain(|task| !task.done);
        }
        if !polled {
            return;
        }
    }
}
