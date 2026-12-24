//! What was come upon where nothing may be done about it: a draw starts nothing, and a read holds no
//! view. It notes what the draw lacked, or what the read met beside its answer, and whoever keeps
//! that hears of it once the draw or the read has gone on.
use std::cell::RefCell;
use std::future::{Future, poll_fn};
use std::rc::Rc;
use std::task::{Poll, Waker};

#[derive(Debug, Default)]
struct Noted<T> {
    wants: T,
    heard: Option<Waker>,
}

/// A clone notes to the one it was cloned from.
#[derive(Debug, Default)]
pub struct Wanted<T>(Rc<RefCell<Noted<T>>>);

impl<T> Clone for Wanted<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: Default + PartialEq> Wanted<T> {
    /// Notes what was come upon; `note` says whether that is news.
    pub fn note(&self, note: impl FnOnce(&mut T) -> bool) {
        let mut noted = self.0.borrow_mut();
        let fresh = note(&mut noted.wants);
        let heard = noted.heard.take_if(|_| fresh);
        drop(noted);
        if let Some(heard) = heard {
            heard.wake();
        }
    }

    /// All that was noted since it was last asked, once something is.
    pub fn next(&self) -> impl Future<Output = T> + use<T> {
        let noted = self.0.clone();
        poll_fn(move |cx| {
            let mut noted = noted.borrow_mut();
            if noted.wants == T::default() {
                noted.heard = Some(cx.waker().clone());
                return Poll::Pending;
            }
            Poll::Ready(std::mem::take(&mut noted.wants))
        })
    }
}
