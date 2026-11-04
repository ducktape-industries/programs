//! A view-owned cancellable FIFO semaphore shared by Walker and Resident jobs.
//! No host calls, subscriptions, sleeps, or polling timers. A Permit covers a
//! whole manifest/image job; dropping either a queued Acquire or Permit frees it.
use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};
const LIMIT: usize = 4;
#[derive(Clone, Default)]
pub struct Budget(Arc<Mutex<State>>);
#[derive(Default)]
struct State {
    active: usize,
    next: u64,
    queue: VecDeque<(u64, Waker)>,
}
pub struct Acquire {
    budget: Budget,
    ticket: Option<u64>,
}
pub struct Permit(Budget);
impl Budget {
    pub fn acquire(&self) -> Acquire {
        Acquire {
            budget: self.clone(),
            ticket: None,
        }
    }
}
impl State {
    fn wake(&self) {
        if self.active < LIMIT
            && let Some((_, w)) = self.queue.front()
        {
            w.wake_by_ref();
        }
    }
}
impl Future for Acquire {
    type Output = Permit;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Permit> {
        let this = self.get_mut();
        let mut state = this.budget.0.lock().expect("read budget poisoned");
        let ticket = *this.ticket.get_or_insert_with(|| {
            state.next = state.next.checked_add(1).expect("read budget exhausted");
            let ticket = state.next;
            state.queue.push_back((ticket, cx.waker().clone()));
            ticket
        });
        if state.active < LIMIT && state.queue.front().is_some_and(|(id, _)| *id == ticket) {
            state.queue.pop_front();
            state.active += 1;
            this.ticket = None;
            state.wake();
            Poll::Ready(Permit(this.budget.clone()))
        } else {
            if let Some((_, w)) = state.queue.iter_mut().find(|(id, _)| *id == ticket) {
                w.clone_from(cx.waker());
            }
            Poll::Pending
        }
    }
}
impl Drop for Acquire {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket {
            let mut state = self.budget.0.lock().expect("read budget poisoned");
            state.queue.retain(|(id, _)| *id != ticket);
            state.wake();
        }
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        let mut state = self.0.0.lock().expect("read budget poisoned");
        state.active -= 1;
        state.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_roles_share_four_slots_and_fifo_cancellation_wakes_next() {
        let budget = Budget::default();
        let resident = budget.clone();
        let mut cx = Context::from_waker(Waker::noop());
        let mut permits = Vec::new();
        for b in [&budget, &resident, &budget, &resident] {
            let Poll::Ready(p) = Pin::new(&mut b.acquire()).poll(&mut cx) else {
                panic!()
            };
            permits.push(p);
        }
        let mut first = budget.acquire();
        let mut second = resident.acquire();
        assert!(Pin::new(&mut first).poll(&mut cx).is_pending());
        assert!(Pin::new(&mut second).poll(&mut cx).is_pending());
        drop(permits.pop());
        assert!(Pin::new(&mut second).poll(&mut cx).is_pending());
        drop(first);
        let Poll::Ready(p) = Pin::new(&mut second).poll(&mut cx) else {
            panic!()
        };
        assert_eq!(budget.0.lock().unwrap().active, 4);
        drop(p);
        drop(permits);
        assert_eq!(budget.0.lock().unwrap().active, 0);
        assert!(budget.0.lock().unwrap().queue.is_empty());
    }
}
