//! A local executor: futures are polled only after their waker fires, each under the press that
//! started it.
use crate::host::{Host, Press};
use futures::channel::oneshot;
use futures::future::{AbortHandle, Abortable, LocalBoxFuture};
use std::future::Future;
use std::pin::Pin;
use std::rc::{Rc, Weak};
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
    run: Run,
}
impl<R> Task<R> {
    pub fn detach(mut self) {
        self.detached = true;
    }
    pub(crate) fn is(&self, run: &Run) -> bool {
        self.run.0.ptr_eq(&run.0)
    }
    pub(crate) fn is_over(&self) -> bool {
        self.run.0.strong_count() == 0
    }
}
/// Which task it is that runs: by this, what a task does as it is over finds the slot that holds
/// the task.
#[derive(Clone)]
pub(crate) struct Run(Weak<()>);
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
pub(crate) fn task<R: 'static, F: Future<Output = R> + 'static>(
    begins: impl FnOnce(Run) -> F,
    press: Option<Press>,
) -> (Task<R>, Running) {
    let goes_on = Rc::new(());
    let run = Run(Rc::downgrade(&goes_on));
    let future = begins(run.clone());
    let (sender, result) = oneshot::channel();
    let (abort, registration) = AbortHandle::new_pair();
    let future = async move {
        let _ = Abortable::new(
            async move {
                let _ = sender.send(future.await);
                drop(goes_on);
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
            run,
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
