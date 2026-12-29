//! What a view keeps current that no slot holds: `cx.keep` runs a read and hands over each thing it
//! read, the first and every one a block moved, until the view lets go; `cx.watch` is one question.
use std::future::Future;

use crate::asks::{Alike, Asks, Landed, Reading};
use crate::host::{Error, malformed, unexpected_reply_variant};
use crate::methods::{Method, Query};
use crate::{Context, Task};

/// A question standing on the node; dropping it lets go of it.
#[derive(Debug)]
pub struct Standing {
    asked: Vec<u8>,
    _heard: Task<()>,
}

impl Standing {
    pub fn asks<A: program::Ask>(&self, ask: A) -> bool {
        self.asked == asked(ask)
    }
}

/// Whose word a kept read is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whence {
    /// a node gave every answer it was made of
    Node,
    /// some of it is as the view last heard it, and no node has given that since
    Memory,
}

pub(crate) fn asked<A: program::Ask>(ask: A) -> Vec<u8> {
    program::asks::query::<A>();
    let query: <A::Program as program::Interface>::Query = ask.into();
    Query::<A::Program>::encode_request(&query)
}

pub(crate) fn answered<A: program::Ask>(bytes: &[u8]) -> Result<A::Reply, Error> {
    let reply = Query::<A::Program>::decode_reply(bytes).map_err(malformed)?;
    A::answer(reply).ok_or_else(unexpected_reply_variant)
}

/// Two answers of one length are read, since the block one was read at takes as many bytes whichever
/// it is.
pub(crate) fn says_the_same<A: program::Ask>(before: &[u8], now: &[u8]) -> bool {
    if before == now {
        return true;
    }
    let read = |bytes: &[u8]| answered::<A>(bytes).ok();
    (before.len() == now.len())
        && (read(before).zip(read(now)))
            .is_some_and(|(before, now)| A::says_the_same(&before, &now))
}

impl<V: 'static> Context<'_, V> {
    pub fn watch<A>(
        &mut self,
        ask: A,
        each: impl FnMut(&mut V, Result<A::Reply, Error>, &mut Context<V>) + 'static,
    ) -> Standing
    where
        A: program::Ask + 'static,
        A::Reply: 'static,
    {
        let asked = asked(ask);
        let (payload, mut each) = (asked.clone(), each);
        let heard = self.keep(
            move |_, reading| reading.ask_raw(payload.clone(), Alike::Typed(says_the_same::<A>)),
            move |view, answer: Result<Vec<u8>, Error>, cx| {
                each(view, answer.and_then(|bytes| answered::<A>(&bytes)), cx);
            },
        );
        Standing {
            asked,
            _heard: heard,
        }
    }

    pub fn keep<T, F>(
        &mut self,
        work: impl FnMut(&mut V, &Reading) -> F + 'static,
        mut each: impl FnMut(&mut V, Result<T, Error>, &mut Context<V>) + 'static,
    ) -> Task<()>
    where
        T: PartialEq + Clone + 'static,
        F: Future<Output = Result<T, Error>> + 'static,
    {
        let mut told = None;
        self.keep_with_whence(work, move |view, read, _, cx| {
            if told.as_ref() == Some(&read) {
                return;
            }
            told = Some(read.clone());
            each(view, read, cx);
        })
    }

    pub fn keep_with_whence<T, F>(
        &mut self,
        mut work: impl FnMut(&mut V, &Reading) -> F + 'static,
        mut each: impl FnMut(&mut V, Result<T, Error>, Whence, &mut Context<V>) + 'static,
    ) -> Task<()>
    where
        T: PartialEq + Clone + 'static,
        F: Future<Output = Result<T, Error>> + 'static,
    {
        let asks = Asks::new(self);
        self.spawn_hearing(async move |this, cx| {
            let mut told: Option<(Result<T, Error>, Whence)> = None;
            loop {
                let begun = this.update(cx, |view, _| work(view, &asks.begin().reading()));
                let Ok(read) = begun else {
                    return;
                };
                let mut read = read.await;
                if read.is_err() && asks.waits_for_a_node() {
                    continue;
                }
                asks.landed(Landed::of(&read));
                loop {
                    let whence = asks.whence();
                    let before = told.as_ref().map(|(before, whence)| (before, *whence));
                    if before != Some((&read, whence)) {
                        told = Some((read.clone(), whence));
                        let is_told = this.update(cx, |view, cx| each(view, read, whence, cx));
                        if is_told.is_err() {
                            return;
                        }
                    }
                    asks.moved_or_given(whence).await;
                    let given = told.as_ref().filter(|_| !asks.has_moved());
                    let Some((given, _)) = given else {
                        break;
                    };
                    read = given.clone();
                }
            }
        })
    }
}

#[cfg(test)]
mod tests;
