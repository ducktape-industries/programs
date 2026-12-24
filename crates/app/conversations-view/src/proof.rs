//! What the network holds of one sealed message, read while its card is open: the bytes posted for
//! it, and the public keys of who is in its conversation.
use conversations_contract::{Resource, ask};
use view::prelude::*;

use crate::{Conversation, Mode, Pane};

#[derive(Default)]
pub(crate) struct Proof {
    of: Option<(String, u64)>,
    pub(crate) held: Loadable<Held>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Held {
    pub(crate) bytes: Option<Vec<u8>>,
    pub(crate) keys: Vec<(u64, [u8; 32])>,
}

impl Conversation {
    pub(crate) fn is_sealed(&self, pane: Pane, seq: u64) -> bool {
        let mut shown = self.shown(pane);
        shown.any(|row| row.seq == seq && crate::sealed::sealed_row(row))
    }

    pub(crate) fn settle_proof(&mut self, cx: &mut Context<Self>) {
        let of = (self.menu.as_ref())
            .filter(|menu| menu.mode == Mode::Proof)
            .map(|menu| (self.room_id(), menu.seq));
        if self.proof.of == of {
            return;
        }
        let held = match &of {
            Some((place, seq)) => {
                let read = held(cx.host(), crate::place::resource(place), *seq);
                Loadable::Loading(cx.land(read, |chat, held, cx| {
                    chat.proof.held = held.into();
                    cx.notify();
                }))
            }
            None => Loadable::Idle,
        };
        self.proof = Proof { of, held };
    }
}

async fn held(host: Host, resource: Resource, seq: u64) -> Result<Held, Error> {
    let posted = ask::MlsSealed {
        resource: resource.clone(),
        after: seq.saturating_sub(1),
        limit: 1,
    };
    let group = ask::Group { resource };
    let (posted, group) = futures::future::try_join(host.query(posted), host.query(group)).await?;
    let bytes = (posted.into_iter())
        .find(|row| row.seq == seq)
        .map(|row| row.message);
    let keys = (group.into_iter())
        .flat_map(|group| group.leaves)
        .flatten()
        .map(|leaf| (leaf.account, leaf.mls_signature_key))
        .collect();
    Ok(Held { bytes, keys })
}
