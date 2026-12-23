//! A view's part in the cards its device keeps on the lock screen (`host.card`): which of its
//! things have one up, and the press that puts one up or takes it off.
pub use ::store::progress::ProgressAsk;
use futures::FutureExt as _;

use crate::methods::{
    CardAsk, HostMethods, LowerHostCard, Method as _, RaiseHostCard, WatchHostCards,
};
use crate::{Context, View};

/// The link paths of the view's things that have a card up, once the device has said it keeps cards.
#[derive(Default)]
pub struct Cards {
    up: Option<Vec<Vec<String>>>,
}

impl Cards {
    pub fn follow<V: View>(cx: &mut Context<V>, of: fn(&mut V) -> &mut Cards) {
        cx.land(cx.host().ask::<HostMethods>(()), move |_, host, cx| {
            if host.is_ok_and(|host| host.has(WatchHostCards::KIND)) {
                Self::watch(cx, of);
            }
        })
        .detach();
    }

    fn watch<V: View>(cx: &mut Context<V>, of: fn(&mut V) -> &mut Cards) {
        cx.follow::<WatchHostCards>((), move |view, up, cx| match up {
            Ok(up) => {
                of(view).up = Some(up);
                cx.notify();
            }
            Err(refused) => cx.log_refused("the cards on the lock screen", &refused),
        })
        .detach();
    }

    pub fn up(&self, path: &[String]) -> Option<bool> {
        let up = self.up.as_ref()?;
        Some(up.iter().any(|held| held == path))
    }

    pub fn press<V: View>(
        &self,
        path: Vec<String>,
        ask: ProgressAsk,
        cx: &mut Context<V>,
        landed: impl FnOnce(&mut V, Option<String>, &mut Context<V>) + 'static,
    ) {
        let host = cx.host();
        let asked = match self.up(&path) {
            Some(true) => host.ask::<LowerHostCard>(path).boxed_local(),
            _ => {
                let ProgressAsk { query, reply } = ask;
                let card = CardAsk { path, query, reply };
                host.ask::<RaiseHostCard>(card).boxed_local()
            }
        };
        cx.land(asked, move |view, done, cx| {
            let refused = done.err().map(|refused| crate::design::sentence(&refused));
            landed(view, refused, cx);
        })
        .detach();
    }
}
