//! A network selects its sender. A relay learns a remote sender only from crosspond's proof of the peer's push role.
pub mod batch;
mod by_trait;
pub mod cards;
mod description;
pub mod devices;
mod halo;
mod limit;
mod says;
mod seen;
mod send;
#[cfg(test)]
mod tests;
mod through;

use abi::open::{Later, Open};
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_trait::Packet;
pub use description::describe;
use devices::{DEVICES, ORDER};
pub use halo::PushHalo;
use program::requires::{Halo, OnAComputer, Requires, WorksFor};
use program::tools::Tools;
use program::{
    AccountNumber, Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx,
    unauthorized,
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
        roles: &[notifications_trait::NAME, egress_trait::NAME],
        halo: Some(Halo {
            grants: &[Capability::Secrets, Capability::Submit],
            targets: &["blobs"],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Phone notices",
        says: "Sends notices and calls to phones whose app is closed.",
        works_for: WorksFor::Unasked,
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
        through::ASKED.table(),
        send::HANDED.table(),
        limit::FOR_ALL.table(),
        limit::OF_ONE.table(),
        limit::SENT.table(),
        limit::REACHED.table(),
    ];

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Push: subscriber_trait, followed_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!(notifications: 2);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        send::cut_off(upgrade.may_wait())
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
            Query::RouteAsked => Reply::RouteAsked(through::ASKED.get(ctx)?.map(Open::from)),
            Query::Waking => Reply::Waking(waking(ctx)?.map(Open::from)),
            Query::Handed => Reply::Handed(send::HANDED.get(ctx)?.map(Open::from)),
            Query::ToCarry { after, limit } => Reply::ToCarry(says::to_carry(ctx, after, limit)?),
            Query::Received { account } => Reply::Received(says::received(ctx, account)?),
            Query::MaySend { link } => Reply::MaySend(limit::may_send(ctx, link)?.into()),
            Query::Limits => Reply::Limits(limit::limits(ctx)?.into()),
            Query::Sent { page } => Reply::Sent(limit::sent(ctx, &page)?),
        })
    }
}

impl Awaiting for Push {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let op = match op {
            Op::Tally { of } if limit::signed_by_this_networks_relay(&ctx)? => {
                return limit::tally(&ctx, of);
            }
            op => op,
        };
        halo_role::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Delegated { key } => {
                delegated(&ctx, key)?;
                ctx.set_return_data(abi::encode(&through::relay_to_say(&ctx)));
                Ok(())
            }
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
            Op::Announced(activity) => {
                subscriber_trait::handed(&ctx)?;
                heard(&ctx, activity)
            }
            Op::DropCards { cards } => cards::dropped(&ctx, &cards),
            Op::DropDevices { devices } => devices::dropped(&ctx, &devices),
            Op::Seen { sender, sealed } => seen::seen(&ctx, sender, sealed.bytes),
            Op::DropSeen { seen } => seen::taken_in(&ctx, &seen),
            Op::Wait { waits } => seen::wait(&ctx, waits),
            Op::Waited { waits } => seen::waited(&ctx, &waits),
            Op::RouteThrough { network, key } => through::route_through(&ctx, network, key).await,
            Op::RelaySaid { delivery } => through::relay_said(&ctx, delivery).await,
            Op::AskOver { link } => through::ask_over(&ctx, link).await,
            Op::SetLimit { a_day, network } => limit::set_limit(&ctx, a_day, network),
            Op::Tally { .. } => Err(unauthorized(
                "only the relay this network runs says what it counted, with the key Routed names",
            )),
        }
    }
}

fn heard(ctx: &ExecCtx, activity: subscriber_trait::Announcement) -> Result<(), Error> {
    through::heard(ctx, &activity)?;
    cards::announced(ctx, activity)
}

fn linked(ctx: &QueryCtx, link: LinkId) -> Result<Option<End>, Error> {
    let open = crosspond_trait::link(ctx, link)?.filter(|row| !row.closed);
    Ok(open.and_then(|row| {
        row.peer.map(|link| End {
            network: row.network,
            link,
        })
    }))
}

fn here(ctx: &QueryCtx, link: LinkId) -> Result<End, Error> {
    let network = crosspond_trait::here(ctx)?.network;
    Ok(End { network, link })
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

fn waking(ctx: &QueryCtx) -> Result<Option<Waking>, Error> {
    let Some(Authority { key, path }) = outbound(ctx)? else {
        return Ok(None);
    };
    let its_slot = halo_role::slot_of(ctx, &ctx.env().program, &key)?;
    let through = match path {
        Path::Local { .. } => None,
        Path::Linked { relay, .. } => Some(relay.network),
    };
    let limit_reached = Later(limit::reached(ctx)?);
    Ok(its_slot.map(|_| Waking {
        key,
        through,
        limit_reached,
    }))
}

fn sender(ctx: &QueryCtx, link: Option<LinkId>) -> Result<Option<Authority>, Error> {
    let Some(link) = link else {
        return Ok(ROUTED
            .get(ctx)?
            .filter(|route| route.link.is_none())
            .map(|route| local(ctx, route.key)));
    };
    let may_use_push_here = crosspond_trait::opened_by(ctx, link, ROLE)?.is_some();
    let Some(key) = PEERS.get(ctx, &link)?.filter(|_| may_use_push_here) else {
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
    let link = crosspond_trait::sent_from(ctx, ROLE)?;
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

fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    identity_role::account_of(ctx, &ctx.env().program)?
        .ok_or_else(|| program::not_found("push holds no account of its own"))
}

fn may_set_route(ctx: &ExecCtx) -> Result<(), Error> {
    programs_role::by_the_vote_or_the_names_holder(ctx, "set the push sender")
}

fn former_link(ctx: &QueryCtx) -> Result<Option<LinkId>, Error> {
    Ok(match ROUTED.get(ctx)? {
        Some(old) => old.link,
        None => ROUTE.get(ctx)?.and_then(|old| old.link),
    })
}

fn delegation(ctx: &QueryCtx, route: Option<&Routed>) -> Result<Change, Error> {
    let next = route.and_then(|new| new.link);
    let revoke = former_link(ctx)?.filter(|old| Some(*old) != next);
    let grant = next.zip(route.map(|new| new.key));
    Ok(Change { revoke, grant })
}

fn packet(to: LinkId, key: Option<Key>, account: AccountNumber) -> Packet {
    Packet {
        to,
        role: ROLE.into(),
        op: abi::encode(&Op::Delegated { key }),
        account,
        told: None,
        about: Vec::new(),
    }
}

async fn send(ctx: &Ctx, to: LinkId, key: Option<Key>) -> Result<u64, Error> {
    crosspond_trait::sent(ctx, packet(to, key, own_account(ctx)?)).await
}

/// Tells the peer of a link the route left that the key holds no longer.
async fn revoked(ctx: &Ctx, left: Option<LinkId>) -> Result<Option<Revocation>, Error> {
    Ok(match left {
        Some(link) if linked(ctx, link)?.is_some() => Some(Revocation::Sent {
            link,
            seq: send(ctx, link, None).await?,
        }),
        Some(link) => Some(Revocation::Disconnected { link }),
        None => None,
    })
}

fn keep(ctx: &ExecCtx, route: Option<&Routed>) {
    match route {
        Some(route) => ROUTED.put(ctx, route),
        None => ROUTED.remove(ctx),
    }
    ROUTE.remove(ctx);
    limit::REACHED.remove(ctx);
}

async fn set(ctx: &Ctx, route: Option<Routed>) -> Result<(), Error> {
    may_set_route(ctx)?;
    let Change { revoke, grant } = delegation(ctx, route.as_ref())?;
    through::forget(ctx, grant.map(|(link, _)| link)).await?;
    let revocation = revoked(ctx, revoke).await?;
    let grant = match grant {
        Some((to, key)) => Some(send(ctx, to, Some(key)).await?),
        None => None,
    };
    ctx.set_return_data(abi::encode(&Update { revocation, grant }));
    keep(ctx, route.as_ref());
    Ok(())
}
