//! What an op of conversations' own does that whoever carries it has to know (the trait `deeds`): each
//! message it posts, changes or takes back, and what it sets.
use ::program::implements::Called;
use ::program::within::Sealed;
use ::program::{Error, QueryCtx};
use deeds_trait::{Deed, Deeds};
use messaging_trait::Op as Asked;
use sealed_posts_trait::Op as Encrypted;

use crate::message::duck_links;
use crate::names::Names;
use crate::program::Conversations;
use crate::state::seq_key;
use crate::{Address, Block, Op, Resource, parse_message};

const HEARS: &str = "what an account hears";
const SAVES: &str = "what an account saves";

impl Deeds for Conversations {
    fn deeds(ctx: &QueryCtx, op: Vec<u8>) -> Result<Vec<Deed>, Error> {
        abi::decode(&op).map_or(Ok(Vec::new()), |op| done_by(ctx, op))
    }

    fn in_its_own(ctx: &QueryCtx, op: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        if let Some(own) = crate::by_trait::posted_sealed(&op) {
            return Ok(Some(abi::encode(&own)));
        }
        let asked = Called::opened::<Asked, Asked>(&op);
        let own = asked.and_then(|asked| crate::by_trait::own_of(ctx, asked));
        Ok(own.map(|own| abi::encode(&own)))
    }

    fn by_trait(_: &QueryCtx, of: &str, op: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        if of == sealed_posts_trait::NAME {
            let Some(Op::PostSealed {
                at,
                message_id,
                words,
                files,
                in_timeline: false,
            }) = abi::decode(&op).ok()
            else {
                return Ok(None);
            };
            if !at.anchor.is_empty() {
                return Ok(None);
            }
            let post = Encrypted::Post {
                at: at.resource,
                message_id,
                words,
                files,
            };
            return Ok(Some(Sealed::of::<Encrypted>(&post).bytes()));
        }
        if of != messaging_trait::NAME {
            return Ok(None);
        }
        let own = abi::decode(&op).ok();
        let post = own.and_then(crate::by_trait::post_of);
        Ok(post.map(|post| Sealed::of::<Asked>(&Asked::Post(post)).bytes()))
    }
}

fn done_by(ctx: &QueryCtx, op: Op) -> Result<Vec<Deed>, Error> {
    Ok(match op {
        Op::Post {
            at,
            message_id,
            blocks,
            ..
        } => vec![says(at, message_id, &blocks)],
        Op::PostText {
            at,
            message_id,
            text,
            ..
        } => vec![says(at, message_id, &parse_message(&text))],
        Op::Notify {
            at,
            message_id,
            text,
            ..
        } => {
            let text = text.unwrap_or_default();
            vec![says(at, message_id, &parse_message(&text))]
        }
        Op::PostMls { at, message_id, .. } | Op::PostSealed { at, message_id, .. } => {
            vec![says(at, message_id, &[])]
        }
        Op::Edit { resource, seq, .. }
        | Op::EditOver { resource, seq, .. }
        | Op::Delete { resource, seq } => vec![Deed::Rewords {
            thread: thread_of(ctx, resource, seq)?,
        }],
        Op::React { resource, seq, .. } => vec![Deed::Touches {
            at: thread_of(ctx, resource, seq)?.threaded(None),
        }],
        Op::Listen {
            resource,
            listening,
        } => [chosen(&resource), sets(HEARS), listens(resource, listening)].concat(),
        Op::SetNotices { resource, .. } | Op::Watch { resource, .. } => {
            [chosen(&resource), sets(HEARS)].concat()
        }
        Op::ChooseForMany {
            resource,
            listening,
            ..
        } => [chosen(&resource), listens(resource, listening)].concat(),
        Op::Save { .. } => sets(SAVES),
        _ => Vec::new(),
    })
}

fn says(at: Address, message_id: String, blocks: &[Block]) -> Deed {
    Deed::Says {
        at,
        message_id,
        links: duck_links(blocks).map(str::to_owned).collect(),
    }
}

fn chosen(resource: &Resource) -> Vec<Deed> {
    vec![Deed::Touches {
        at: Address::of(resource.clone()),
    }]
}

fn sets(what: &str) -> Vec<Deed> {
    vec![Deed::Sets {
        what: what.to_owned(),
    }]
}

fn listens(resource: Resource, listening: bool) -> Vec<Deed> {
    let at = Address::of(resource);
    listening
        .then_some(Deed::Listens { at })
        .into_iter()
        .collect()
}

/// The thread a message stands in, or the one it is the first of.
fn thread_of(ctx: &QueryCtx, resource: Resource, seq: u64) -> Result<Address, Error> {
    let mut stored = resource.clone();
    Names::stored(ctx).resource(&mut stored)?;
    let said = crate::state::message(ctx, &seq_key(&stored.key()), seq).ok();
    let placed = said.and_then(|said| Some((Address::of_root_key(&said.root_key)?, said.thread)));
    let Some((mut at, thread)) = placed else {
        return Ok(Address::in_thread(resource, Some(seq)));
    };
    Names::current(ctx).address(&mut at)?;
    Ok(at.threaded(Some(thread.unwrap_or(seq))))
}
