//! What a view keeps current that no slot holds: `cx.keep` runs a read and hands over each thing it
//! read, the first and every one a block moved, until the view lets go; `cx.watch` is one question.
use std::future::Future;

use crate::asks::{Asks, Reading};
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

pub(crate) fn asked<A: program::Ask>(ask: A) -> Vec<u8> {
    let query: <A::Program as program::Interface>::Query = ask.into();
    Query::<A::Program>::encode_request(&query)
}

pub(crate) fn answered<A: program::Ask>(bytes: &[u8]) -> Result<A::Reply, Error> {
    let reply = Query::<A::Program>::decode_reply(bytes).map_err(malformed)?;
    A::answer(reply).ok_or_else(unexpected_reply_variant)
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
            move |_, reading| reading.ask_raw(payload.clone()),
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
        mut work: impl FnMut(&mut V, &Reading) -> F + 'static,
        mut each: impl FnMut(&mut V, Result<T, Error>, &mut Context<V>) + 'static,
    ) -> Task<()>
    where
        T: PartialEq + Clone + 'static,
        F: Future<Output = Result<T, Error>> + 'static,
    {
        let asks = Asks::new(self);
        self.spawn_hearing(async move |this, cx| {
            let mut told = None;
            loop {
                asks.begin();
                let reading = asks.reading();
                let Ok(read) = this.update(cx, |view, _| work(view, &reading)) else {
                    return;
                };
                let read = read.await;
                if read.is_err() && asks.waits_for_a_node() {
                    continue;
                }
                asks.landed();
                let moved = told.as_ref() != Some(&read);
                if moved {
                    told = Some(read.clone());
                    if this.update(cx, |view, cx| each(view, read, cx)).is_err() {
                        return;
                    }
                }
                asks.moved().await;
            }
        })
    }
}

#[cfg(test)]
mod tests;
