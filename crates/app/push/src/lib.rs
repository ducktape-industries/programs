//! A network selects its sender. A relay learns a remote sender only from crosspond's proof of the peer's push role.
pub mod batch;
mod description;
pub use description::describe;
pub mod devices;
mod halo;
mod send;
#[cfg(test)]
mod tests;

use abi::BlobId;
use batch::{Authority, End, Path, Signed};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::{self as crosspond, LinkId};
use devices::{DEVICES, Device, ORDER, Registration, Retired};
use program::tools::Tools;
use program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, unexpected_reply};
use store::{Item, Map, PageRequest, PageResponse};

pub use push_contract::PROGRAM;
pub const ROLE: &str = "push";

pub use halo::PushHalo;
pub use push_contract::{Key, Relay};
const ROUTE: Item<Route> = Item::new("route");
const PEERS: Map<LinkId, Key> = Map::new("peer/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Route {
    pub link: Option<LinkId>,
    pub key: Key,
    pub relay: Relay,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "A network's sender of sealed push batches and the authority its push role delegates to a relay. Only delegation and revocation use crosspond, not notifications."
)]
pub enum Op {
    #[tool_op(description = "The vote or this program's name holder selects the route: the link to the network that keeps the relay's trusted sending keys (none where this network keeps them), the sending key, and the relay's address and key, which devices seal their provider tokens to. Null clears the route. Returns the status of any revocation and the crosspond sequence of a new grant, not delivery receipts.", returns = Update, example = set_example)]
    SetSender { route: Option<Route> },
    #[tool_op(description = "Only a verified peer push role, delivered through crosspond, can set or revoke its sending key.", example = delegated_example)]
    Delegated { key: Option<Key> },
    #[tool_op(description = "A device key signs its own fresh sealed enrollment to this network's sender. The seal replaces its previous one.", example = register_example)]
    Register { sender: Key, sealed: Vec<u8> },
    #[tool_op(description = "The device signing this frame removes its own registration.", example = unregister_example)]
    Unregister,
    #[tool_op(description = "The sending node hands the relay a batch: its signed header, a blob holding the body's wakes, and, in the body's order, the registration each wake was built from. Push posts the body through egress to the route's relay with the header in `push-batch` and removes each registration whose wake the relay's receipt calls gone, unless it was replaced since. Only a frame signed by the route's sending key.", example = send_example)]
    Send {
        signed: Signed,
        body: BlobId,
        wakes: Vec<Retired>,
    },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Push)]
pub enum Query {
    #[ask(Reply::Route(Option<Route>))]
    #[reads(ROUTE)]
    #[tool_query(description = "The home network's selected relay and sending key, if set.", example = route_example)]
    Route,
    #[ask(Reply::Authority(Option<Authority>))]
    #[reads(ROUTE, PEERS)]
    #[tool_query(description = "The effective sender and path here, for an open peer link or null for local delivery. Null answer means no permission.", example = sender_example)]
    Sender { link: Option<LinkId> },
    #[ask(Reply::Authority(Option<Authority>))]
    #[reads(ROUTE)]
    #[tool_query(description = "The path and key the home sender signs with, or null if there is no active route.", example = outbound_example)]
    Outbound,
    #[ask(Reply::Devices(PageResponse<Device>))]
    #[reads(ROUTE, DEVICES)]
    #[tool_query(description = "A page of the account's sealed registrations still active for the home sender. Follow next even after an empty page.", example = devices_example)]
    Devices { account: u64, page: PageRequest },
    #[ask(Reply::Registration(Option<Registration>))]
    #[reads(DEVICES)]
    #[tool_query(description = "One device key's sealed registration on an account as it is kept, or null. A device reads its own to see whether its enrollment still stands: null once the sender retired it, and another sender or generation than the current ones once the route or the key's membership moved.", example = registration_example)]
    Registration { account: u64, key: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Route(Option<Route>),
    Authority(Option<Authority>),
    Devices(PageResponse<Device>),
    Registration(Option<Registration>),
}

fn set_example() -> Op {
    Op::SetSender {
        route: Some(Route {
            link: Some(1),
            relay: Relay {
                at: "https://push.example.org".into(),
                key: [3; 32],
            },
            key: [1; 32],
        }),
    }
}

fn delegated_example() -> Op {
    Op::Delegated { key: None }
}

fn route_example() -> Query {
    Query::Route
}

fn sender_example() -> Query {
    Query::Sender { link: Some(1) }
}

fn outbound_example() -> Query {
    Query::Outbound
}

fn register_example() -> Op {
    Op::Register {
        sender: [1; 32],
        sealed: vec![],
    }
}

fn unregister_example() -> Op {
    Op::Unregister
}

fn send_example() -> Op {
    Op::Send {
        signed: Signed {
            header: batch::Header {
                path: Path::Local {
                    network: b"network".to_vec(),
                },
                destination: [3; 32],
                sequence: 1,
                bytes: 0,
                digest: [0; 32],
            },
            signature: vec![],
        },
        body: BlobId::Sha256([0; 32]),
        wakes: vec![],
    }
}

fn devices_example() -> Query {
    Query::Devices {
        account: 15,
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

fn registration_example() -> Query {
    Query::Registration {
        account: 15,
        key: vec![1; 32],
    }
}

pub struct Push;

impl Program for Push {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [program::schema::Table] =
        &[ROUTE.table(), PEERS.table(), DEVICES.table(), ORDER.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Route => Reply::Route(ROUTE.get(ctx)?),
            Query::Sender { link } => Reply::Authority(sender(ctx, link)?),
            Query::Outbound => Reply::Authority(outbound(ctx)?),
            Query::Devices { account, page } => {
                Reply::Devices(devices::devices(ctx, account, page)?)
            }
            Query::Registration { account, key } => {
                Reply::Registration(DEVICES.get(ctx, &(account, key))?)
            }
        })
    }
}

impl Awaiting for Push {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::SetSender { route } => set(&ctx, route).await,
            Op::Delegated { key } => delegated(&ctx, key),
            Op::Register { sender, sealed } => devices::register(&ctx, sender, sealed),
            Op::Unregister => devices::unregister(&ctx),
            Op::Send {
                signed,
                body,
                wakes,
            } => send::send(&ctx, &signed, body, wakes).await,
        }
    }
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
    let Some(Route { link, key, .. }) = ROUTE.get(ctx)? else {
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
        return Ok(ROUTE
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Revocation {
    Sent { link: LinkId, seq: u64 },
    Disconnected { link: LinkId },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Update {
    pub revocation: Option<Revocation>,
    pub grant: Option<u64>,
}

struct Change {
    revoke: Option<LinkId>,
    grant: Option<(LinkId, Key)>,
}

fn delegation(ctx: &ExecCtx, route: Option<&Route>) -> Result<Change, Error> {
    programs::by_the_vote_or_the_names_holder(ctx, "set the push sender")?;
    let previous = ROUTE.get(ctx)?.and_then(|old| old.link);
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

async fn set(ctx: &Ctx, route: Option<Route>) -> Result<(), Error> {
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
        Some(route) => ROUTE.put(ctx, &route),
        None => ctx.delete(ROUTE.key()),
    }
    Ok(())
}
