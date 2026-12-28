//! A network selects its sender. A relay learns a remote sender only from crosspond's proof of the peer's push role.
pub mod batch;
pub mod cards;
mod description;
pub mod devices;
mod halo;
mod says;
mod seen;
mod send;
#[cfg(test)]
mod tests;

use abi::open::Open;
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract as crosspond;
pub use description::describe;
use devices::{DEVICES, ORDER};
pub use halo::PushHalo;
use program::requires::{Halo, OnAComputer, Requires};
use program::tools::Tools;
use program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, unexpected_reply,
};
pub use push_contract::*;
use store::{Item, Map};

/// A route set before relays named a web key: no one sends by it, and `SetRoute` takes its place.
const ROUTE: Item<Route> = Item::new("route");
const ROUTED: Item<Routed> = Item::new("routed");
const PEERS: Map<LinkId, Key> = Map::new("peer/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Route {
    link: Option<LinkId>,
    key: Key,
    relay: Relay,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Relay {
    at: String,
    key: Key,
}

pub struct Push;

impl Program for Push {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[push_contract::ROLE];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[notifications_contract::ROLE, ::program::abi::role::EGRESS],
        halo: Some(Halo {
            grants: &[Capability::Secrets, Capability::Submit],
            targets: &["blobs"],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Phone notices",
        says: "Sends notices and calls to phones whose app is closed.",
        has_switch: false,
    });

    const TABLES: &'static [program::schema::Table] = &[
        ROUTE.table(),
        PEERS.table(),
        DEVICES.table(),
        ORDER.table(),
        ROUTED.table(),
        cards::RAISED.table(),
        cards::AT.table(),
        cards::MOVED.table(),
        seen::SEEN.table(),
        seen::WAITED.table(),
    ];

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Sender { link } => Reply::Authority(sender(ctx, link)?),
            Query::Outbound => Reply::Authority(outbound(ctx)?),
            Query::Devices { account, page } => {
                Reply::Devices(devices::devices(ctx, account, page)?)
            }
            Query::Registration { account, key } => {
                Reply::Registration(DEVICES.get(ctx, &(account, key))?)
            }
            Query::Routed => Reply::Routed(ROUTED.get(ctx)?.map(Open::from)),
            Query::Registered { account, key } => {
                Reply::Registered(DEVICES.get(ctx, &(account, key))?.map(Open::from))
            }
            Query::Cards { account, key, page } => {
                Reply::Cards(cards::cards(ctx, &(account, key), &page)?)
            }
            Query::CardsAt { address, page } => {
                Reply::Cards(cards::cards_at(ctx, &address, &page)?)
            }
            Query::SeenTo { account, key } => Reply::SeenTo(devices::seen_to(ctx, account, &key)?),
            Query::Says { change } => Reply::Says(says::says(ctx, change)?),
        })
    }
}

impl Awaiting for Push {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_contract::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Delegated { key } => delegated(&ctx, key),
            Op::Unregister => devices::unregister(&ctx),
            Op::SendBatch {
                signed,
                body,
                wakes,
            } => send::send_batch(&ctx, &signed, body, wakes).await,
            Op::SetRoute { route } => set(&ctx, route).await,
            Op::Enroll { sender, sealed } => devices::enroll(&ctx, sender, sealed),
            Op::RaiseCard {
                address,
                asks,
                sender,
                sealed,
            } => cards::raise(&ctx, &address, asks, sender, sealed),
            Op::LowerCard { address } => cards::lower(&ctx, &address),
            Op::Announced(activity) => cards::announced(&ctx, activity),
            Op::DropCards { cards } => cards::dropped(&ctx, &cards),
            Op::DropDevices { devices } => devices::dropped(&ctx, &devices),
            Op::Seen { sender, sealed } => seen::seen(&ctx, sender, sealed.bytes),
            Op::DropSeen { seen } => seen::taken_in(&ctx, &seen),
            Op::Wait { waits } => seen::wait(&ctx, waits),
            Op::Waited { waits } => seen::waited(&ctx, &waits),
        }
    }
}

fn announced_as() -> Vec<u8> {
    vec![9]
}

fn linked(ctx: &QueryCtx, link: LinkId) -> Result<Option<End>, Error> {
    let env = ctx.env();
    let target = env.role(abi::role::CROSSPOND)?;
    match ctx.query(target, &crosspond::Query::Link { link })? {
        crosspond::Reply::Link(row) => Ok(row.filter(|row| !row.closed).and_then(|row| {
            row.peer.map(|link| End {
                network: row.network,
                link,
            })
        })),
        other => Err(unexpected_reply(target, "Link", &other)),
    }
}

fn here(ctx: &QueryCtx, link: LinkId) -> Result<End, Error> {
    let env = ctx.env();
    let target = env.role(abi::role::CROSSPOND)?;
    match ctx.query(target, &crosspond::Query::Home)? {
        crosspond::Reply::Home(network) => Ok(End { network, link }),
        other => Err(unexpected_reply(target, "Home", &other)),
    }
}

fn local(ctx: &QueryCtx, key: Key) -> Authority {
    Authority {
        key,
        path: Path::Local {
            network: ctx.env().chain_id.clone(),
        },
    }
}

fn outbound(ctx: &QueryCtx) -> Result<Option<Authority>, Error> {
    let Some(Routed { link, key, .. }) = ROUTED.get(ctx)? else {
        return Ok(None);
    };
    let Some(link) = link else {
        return Ok(Some(local(ctx, key)));
    };
    let Some(relay) = linked(ctx, link)? else {
        return Ok(None);
    };
    let source = here(ctx, link)?;
    Ok(Some(Authority {
        key,
        path: Path::Linked { source, relay },
    }))
}

fn sender(ctx: &QueryCtx, link: Option<LinkId>) -> Result<Option<Authority>, Error> {
    let Some(link) = link else {
        return Ok(ROUTED
            .get(ctx)?
            .filter(|route| route.link.is_none())
            .map(|route| local(ctx, route.key)));
    };
    let Some(key) = PEERS.get(ctx, &link)? else {
        return Ok(None);
    };
    let Some(source) = linked(ctx, link)? else {
        return Ok(None);
    };
    let relay = here(ctx, link)?;
    Ok(Some(Authority {
        key,
        path: Path::Linked { source, relay },
    }))
}

fn delegated(ctx: &ExecCtx, key: Option<Key>) -> Result<(), Error> {
    let link = crosspond::delegated_from(ctx, ROLE)?;
    match key {
        Some(key) => PEERS.put(ctx, &link, &key),
        None => PEERS.remove(ctx, &link),
    }
    Ok(())
}

struct Change {
    revoke: Option<LinkId>,
    grant: Option<(LinkId, Key)>,
}

fn delegation(ctx: &ExecCtx, route: Option<&Routed>) -> Result<Change, Error> {
    programs_contract::by_the_vote_or_the_names_holder(ctx, "set the push sender")?;
    let previous = match ROUTED.get(ctx)? {
        Some(old) => old.link,
        None => ROUTE.get(ctx)?.and_then(|old| old.link),
    };
    let next = route.and_then(|new| new.link);
    let revoke = previous.filter(|old| Some(*old) != next);
    let grant = next.zip(route.map(|new| new.key));
    Ok(Change { revoke, grant })
}

fn packet(ctx: &ExecCtx, to: LinkId, key: Option<Key>) -> Result<crosspond::Op, Error> {
    Ok(crosspond::Op::SendFor {
        to,
        port: ROLE.into(),
        op: abi::encode(&Op::Delegated { key }),
        deadline: None,
        account: ctx.sender_account()?,
        told: None,
    })
}

async fn send(ctx: &Ctx, to: LinkId, key: Option<Key>) -> Result<u64, Error> {
    let target = ctx.env().role(abi::role::CROSSPOND)?.clone();
    ctx.call(target, &packet(ctx, to, key)?).await
}

async fn set(ctx: &Ctx, route: Option<Routed>) -> Result<(), Error> {
    let change = delegation(ctx, route.as_ref())?;
    let revocation = match change.revoke {
        Some(link) if linked(ctx, link)?.is_some() => Some(Revocation::Sent {
            link,
            seq: send(ctx, link, None).await?,
        }),
        Some(link) => Some(Revocation::Disconnected { link }),
        None => None,
    };
    let grant = match change.grant {
        Some((to, key)) => Some(send(ctx, to, Some(key)).await?),
        None => None,
    };
    ctx.set_return_data(abi::encode(&Update { revocation, grant }));
    match route {
        Some(route) => ROUTED.put(ctx, &route),
        None => ROUTED.remove(ctx),
    }
    ROUTE.remove(ctx);
    Ok(())
}
