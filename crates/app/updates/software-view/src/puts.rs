//! The puts of a press: code on its way to the network, from its start until enough validators hold it.
//! The page says so for just as long, since none refuses it where too few of their computers are on.
use std::rc::Rc;

use view::Task;
use view::methods::{BlobBody, PutBlobs};
use view::prelude::*;

use crate::{CHANGED, Software, shelf};

#[derive(Clone)]
pub struct Puts(Rc<dyn Fn(bool)>);

impl Puts {
    pub(crate) fn while_on(self, is_on: impl Fn() -> bool + 'static) -> Self {
        Self(Rc::new(move |putting| {
            if is_on() {
                (self.0)(putting);
            }
        }))
    }

    /// Answers the digest of each blob, in their order.
    pub async fn put(&self, host: &Host, code: PutBlobs) -> Result<Vec<[u8; 32]>, Error> {
        let named = code.blobs.iter().filter_map(|blob| match &blob.body {
            BlobBody::Offered { blob, .. } => Some(blob.clone()),
            _ => None,
        });
        let named: Vec<String> = named.collect();
        (self.0)(true);
        let held = host.put(code).await;
        (self.0)(false);
        let refusal = match held {
            Ok(held) => return Ok(held),
            Err(refusal) => refusal,
        };
        let offers = shelf::catalog(host.clone()).await;
        let has_moved_on = offers.is_ok_and(|offers| !offers.offers_all(&named));
        Err(refused(refusal, has_moved_on))
    }
}

/// What a refused put says. The node tells nobody as it takes its next release, so a page that stood
/// open names files of the one before, which its node no longer has to give.
pub fn refused(refusal: Error, has_moved_on: bool) -> Error {
    match has_moved_on {
        true => Error::new(abi::reason::WRONG_STATE, CHANGED),
        false => refusal,
    }
}

impl Software {
    /// `Context::land` for work that may put code.
    pub(crate) fn land_with_puts<T: 'static>(
        &mut self,
        work: impl AsyncFnOnce(Puts) -> Result<T, Error> + 'static,
        land: impl FnOnce(&mut Self, Result<T, Error>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        self.is_putting = false;
        cx.spawn(async move |this, cx| {
            let (view, app) = (this.clone(), cx.clone());
            let puts = Puts(Rc::new(move |is_out| {
                let _ = view.update(&mut app.clone(), |view, cx| {
                    view.is_putting = is_out;
                    cx.notify();
                });
            }));
            let answer = work(puts).await;
            let _ = this.update(cx, |view, cx| land(view, answer, cx));
        })
    }
}
