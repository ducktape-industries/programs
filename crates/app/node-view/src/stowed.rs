//! What the connected node says it let go of, and how far each storage of the network has it: its own
//! word, asked again at each new head while the network lists a storage, and dropped with the node.
use abi::stowed::Stowage;
use blobs_contract::{Contract as Blobs, Query as Asks, Reply};
use view::methods::Query;
use view::prelude::*;

use crate::log_refused;
use crate::storages::unexpected;

#[derive(Default)]
pub(crate) struct Stowed {
    pub(crate) stowage: Reread<Stowage>,
    node: Option<Vec<u8>>,
    lists: bool,
}

impl Stowed {
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if !self.lists {
            return;
        }
        let host = cx.host().at_heads();
        cx.reread_showing(
            self,
            |stowed| &mut stowed.stowage,
            |stowed| {
                (
                    stowed.stowage.ready().cloned(),
                    stowed.stowage.failed().cloned(),
                )
            },
            move |stowed, _| stowage(host, stowed.stowage.ready().is_some()),
            Self::read,
        );
    }

    pub(crate) fn listed(&mut self, lists: bool, cx: &mut Context<Self>) {
        self.lists = lists;
        self.read(cx);
    }

    pub(crate) fn told_by(&mut self, node: Option<Vec<u8>>, cx: &mut Context<Self>) {
        if self.node == node {
            return;
        }
        self.node = node;
        self.stowage = Reread::default();
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn is_told_by(&self, node: &[u8]) -> bool {
        self.node.as_deref() == Some(node)
    }
}

async fn stowage(host: Host, is_shown: bool) -> Result<Stowage, Error> {
    let answer = match host.ask::<Query<Blobs>>(Asks::Stowage).await {
        Ok(Reply::Stowage(stowage)) => stowage.read().ok_or_else(unexpected),
        Ok(_) => Err(unexpected()),
        Err(refusal) => Err(refusal),
    };
    if let Some(refusal) = answer.as_ref().err().filter(|_| is_shown) {
        log_refused(&host, "what this node let go of", refusal);
    }
    answer
}
