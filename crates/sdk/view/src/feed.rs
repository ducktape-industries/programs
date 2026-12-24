//! What a node tells block after block, for as long as it is wanted: a feed that ended for want of a node
//! opens again once the app says it is connected.
use futures::StreamExt;
use futures::stream::LocalBoxStream;

use crate::host::{Error, Host};
use crate::methods::{ChainHeads, Method, Session};

pub(crate) enum Told<T> {
    Item(T),
    /// The feed had ended and the app is connected: what was refused meanwhile may be asked again.
    Connected,
}

pub(crate) struct Feed<D: Method> {
    request: D::Request,
    items: Option<LocalBoxStream<'static, Result<D::Reply, Error>>>,
    sessions: Option<LocalBoxStream<'static, Result<Session, Error>>>,
}

impl<D: Method> Feed<D>
where
    D::Request: Clone,
    D::Reply: 'static,
{
    pub(crate) fn open(request: D::Request, host: &Host) -> Self {
        let items = host.subscribe::<D>(request.clone()).boxed_local();
        Self {
            request,
            items: Some(items),
            sessions: None,
        }
    }

    pub(crate) async fn next(&mut self, host: &Host) -> Option<Told<D::Reply>> {
        let items = self
            .items
            .get_or_insert_with(|| host.subscribe::<D>(self.request.clone()).boxed_local());
        while let Some(item) = items.next().await {
            if let Ok(item) = item {
                return Some(Told::Item(item));
            }
        }
        self.items = None;
        if self.sessions.is_none() {
            self.sessions = Some(host.sessions()?.boxed_local());
        }
        while let Some(session) = self.sessions.as_mut()?.next().await {
            if session.is_ok_and(|session| session.connected) {
                return Some(Told::Connected);
            }
        }
        None
    }
}

/// When what got no answer from a node may be asked again.
pub struct AskAgain {
    host: Host,
    heads: Feed<ChainHeads>,
    standing: Option<u64>,
}

impl AskAgain {
    pub fn new(host: Host) -> Self {
        Self {
            heads: Feed::open((), &host),
            standing: None,
            host,
        }
    }

    pub async fn due(&mut self) -> bool {
        while let Some(told) = self.heads.next(&self.host).await {
            let is_due = match told {
                Told::Connected => true,
                Told::Item(head) => {
                    let stood = self.standing.replace(head.height);
                    stood.is_some_and(|stood| head.height > stood)
                }
            };
            if is_due {
                return true;
            }
        }
        false
    }
}
