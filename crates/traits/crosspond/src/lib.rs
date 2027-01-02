//! The `crosspond` trait: a program sends an op to the program of a role on a linked network, offers
//! blobs over a link and asks for them, and reads which networks are linked, whichever program keeps
//! the links. What another network sends arrives at the role's program as an op of its own, not here.
use std::future::Future;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::awaiting::Root;
use program::within::{ask, call, filled_by, filler, wait, wanted_of};
use program::{
    AccountNumber, Cause, Ctx, Error, ExecCtx, MessageId, ProgramId, QueryCtx, code, not_found,
    unauthorized, unexpected_reply, wrong_state,
};

use abi::{BlobId, NetworkId, Refusal};

pub use abi::carrier::crosspond::{Link, LinkId};
pub use program::crosspond::Version;

program::within!("crosspond");

/// The most links one page of [`Links`] holds, and the most a page that goes over a link carries.
pub const MAX_PAGE: u32 = 64;

/// What every link's address ([`announced_at`]) stands below, under the program that keeps the links:
/// whoever listens there hears of each link and of nothing else that program announces.
pub const LINK: &str = "link";

/// The kind of what is announced at [`announced_at`] once a link closes for good; its event is the
/// link's number.
pub const CLOSED_KIND: &str = "closed";

/// The kind of what is announced there once a link's other end is known; its event is [`Known`].
pub const LINKED_KIND: &str = "linked";

/// The link packets go over from now on, and the network it leads to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Known {
    pub link: LinkId,
    pub network: NetworkId,
}

pub fn announced_at(seat: &ProgramId, link: LinkId) -> Option<String> {
    ducklink::path(seat, &[LINK, &link.to_string()])
}

pub fn closed(event: &[u8]) -> Result<LinkId, Error> {
    abi::decode(event).map_err(program::kernel::error_from)
}

pub fn known(event: &[u8]) -> Result<Known, Error> {
    abi::decode(event).map_err(program::kernel::error_from)
}

/// An op for the program of a role on a linked network, for an account of this one. Only the program
/// that fills the same role here sends one, and it speaks for its network there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Packet {
    pub to: LinkId,
    pub role: String,
    pub op: Vec<u8>,
    pub account: AccountNumber,
    /// The front of an op of the caller's own: it is run with the [`Delivery`] after it once the
    /// other network has answered.
    pub told: Option<Vec<u8>>,
    /// Accounts of this network the op names, whose names and keys go with it.
    pub about: Vec<AccountNumber>,
}

/// What came of a packet: the other network's answer, or why it took none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Delivery {
    pub to: LinkId,
    pub seq: u64,
    pub result: Result<Vec<u8>, Refusal>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Carrying {
    /// Asked, and nothing fetches it yet.
    Open = 0,
    /// A computer of this network, by its node key, fetches it.
    Claimed { key: Vec<u8> } = 1,
    /// The bytes are held on this network.
    Received = 2,
    /// The fetch ended without the bytes; asking again is a new request.
    Failed { why: String } = 3,
    /// The program that asked withdrew it.
    Cancelled = 4,
}

/// The number of a blob's request at the program that keeps the links, never a packet's: only that
/// program's answer gives one ([`asked`], [`Carried`]). On the wire and in a row it is the plain
/// number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Request(u64);

impl Request {
    pub fn number(self) -> u64 {
        self.0
    }
}

impl BorshSchema for Request {
    fn declaration() -> borsh::schema::Declaration {
        u64::declaration()
    }

    fn add_definitions_recursively(
        definitions: &mut std::collections::BTreeMap<
            borsh::schema::Declaration,
            borsh::schema::Definition,
        >,
    ) {
        u64::add_definitions_recursively(definitions);
    }
}

/// What the program that asked for a blob is told when its request ends, after its told bytes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carried {
    pub request: Request,
    pub blob: BlobId,
    pub state: Carrying,
}

impl Carried {
    /// One as an op's example shows it.
    pub fn example() -> Carried {
        Carried {
            request: Request(1),
            blob: BlobId::Sha256([7; 32]),
            state: Carrying::Received,
        }
    }
}

/// The bytes that tell a caller how its request numbered `request` ended, a [`Carried`]: for the
/// program that keeps the links, whose number it is.
pub fn carried(request: u64, blob: BlobId, state: Carrying) -> Vec<u8> {
    abi::encode(&Carried {
        request: Request(request),
        blob,
        state,
    })
}

/// The front of the caller's own op, which ends in the [`Carried`]: what [`Wanted::told`] takes.
pub fn told<Op: BorshSerialize>(op: impl FnOnce(Carried) -> Op) -> Vec<u8> {
    let example = Carried::example();
    let tail = abi::encode(&example).len();
    let mut front = abi::encode(&op(example));
    front.truncate(front.len() - tail);
    front
}

/// A blob asked of a linked network, which gives it where its program of the same role offers it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wanted {
    pub link: LinkId,
    pub role: String,
    pub blob: BlobId,
    pub len: u64,
    /// The front of an op of the caller's own: it is run with the [`Carried`] after it once the
    /// request ends.
    pub told: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Withdrawn {
    Offered {
        link: LinkId,
        role: String,
        blobs: Vec<BlobId>,
    } = 0,
    /// A request, by its number.
    Asked(Request) = 1,
}

/// How a packet running here is answered when its own run is not the end of the work.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answered {
    /// Said while the packet runs.
    Later = 0,
    Now(Result<Vec<u8>, Refusal>) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// Every link to the network called so here ([`Linked::called`]).
    Called(String) = 0,
    /// Every open link whose network this one hears in a role.
    Heard { role: String } = 1,
    /// Every link to the network of this id, open or closed.
    To(NetworkId) = 2,
}

abi::words! {
    /// What opened a role to a link. Of several, the first in this order.
    pub enum OpenedBy {
        /// This network named the link for the role: as it linked with it or later.
        Name = 0,
        /// The door the other network came in through gives the role to every newcomer.
        Door = 1,
        /// The program that fills the role takes it from every link.
        Program = 2,
    }
}

/// A link, and what the program there has shown it understands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Linked {
    /// Its `refused` names what the program itself keeps of letters that did not get through. That no computer
    /// carries them at all, or that those which do may not do all of it, is told to people alone, by that
    /// program's own screen and queries.
    pub link: Link,
    /// What this network calls that one, by which its accounts are told from everyone else's: no
    /// other goes by it here, whatever name each gave itself. None where nothing is said of it.
    pub called: Option<String>,
    /// The versions of the asked role's protocol the other end proved it speaks, oldest first; none
    /// where no role was asked of or it has proved none yet.
    pub speaks: Option<Vec<Version>>,
    /// What lets the other end use the asked role here; none where no role was asked of, the role is
    /// shut to it or the link is closed.
    pub opened_by: Option<OpenedBy>,
    /// Whether the other end hears it when an account this network told it of changes its keys.
    pub hears_changed_keys: bool,
}

/// Whoever may link this network and close a link, beside the validators' vote.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Holder {
    /// The validators' vote alone.
    Vote = 0,
    /// One account, beside the vote.
    Account(AccountNumber) = 1,
    /// Any of several accounts, beside the vote.
    Accounts(Vec<AccountNumber>) = 2,
}

impl Holder {
    pub fn lists(&self, account: AccountNumber) -> bool {
        match self {
            Holder::Vote => false,
            Holder::Account(held) => *held == account,
            Holder::Accounts(held) => held.contains(&account),
        }
    }
}

/// This network as others link to it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Here {
    pub network: NetworkId,
    /// The name it was founded with, where that is known.
    pub name: Option<String>,
    pub holder: Holder,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Links {
    pub links: Vec<LinkId>,
    pub next: Option<LinkId>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Answers the packet's number on its link.
    Send(Packet) = 0,
    /// Held blobs, each with its length, that the other network may fetch in this role.
    Offer {
        link: LinkId,
        role: String,
        blobs: Vec<(BlobId, u64)>,
    } = 1,
    /// Answers the request's number.
    Request(Wanted) = 2,
    Withdraw(Withdrawn) = 3,
    /// Answers the packet that runs, or ran, here as this message.
    Answer {
        message: u64,
        answered: Answered,
    } = 4,
}

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Link(Option<Linked>))]
    Link { link: LinkId, role: Option<String> } = 0,
    #[ask(Reply::Links(crate::Links))]
    Links {
        which: Which,
        after: Option<LinkId>,
        limit: Option<u32>,
    } = 1,
    #[ask(Reply::Here(crate::Here))]
    Here = 2,
    /// The link over which the program of this role there sent the packet that runs here as this
    /// message; none where one of its accounts sent it, or no packet runs as it.
    #[ask(Reply::Sender(Option<LinkId>))]
    Sender { message: u64, role: String } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Link(Option<Linked>) = 0,
    Links(Links) = 1,
    Here(Here) = 2,
    Sender(Option<LinkId>) = 3,
}

pub trait Crosspond {
    fn send(ctx: &Ctx, packet: Packet) -> impl Future<Output = Result<u64, Error>> + 'static;

    fn offer(
        ctx: &ExecCtx,
        link: LinkId,
        role: String,
        blobs: Vec<(BlobId, u64)>,
    ) -> Result<(), Error>;

    fn request(ctx: &ExecCtx, wanted: Wanted) -> Result<u64, Error>;

    fn withdraw(ctx: &ExecCtx, withdrawn: Withdrawn) -> Result<(), Error>;

    fn answer(ctx: &ExecCtx, message: u64, answered: Answered) -> Result<(), Error>;

    fn link(ctx: &QueryCtx, link: LinkId, role: Option<String>) -> Result<Option<Linked>, Error>;

    fn links(
        ctx: &QueryCtx,
        which: Which,
        after: Option<LinkId>,
        limit: Option<u32>,
    ) -> Result<Links, Error>;

    fn here(ctx: &QueryCtx) -> Result<Here, Error>;

    fn sender(ctx: &QueryCtx, message: u64, role: &str) -> Result<Option<LinkId>, Error>;
}

pub fn take<C: Crosspond>(ctx: &Ctx, op: Op) -> Root {
    let ctx = ctx.clone();
    Box::pin(async move {
        let number = match op {
            Op::Send(packet) => C::send(&ctx, packet).await?,
            Op::Request(wanted) => C::request(&ctx, wanted)?,
            Op::Offer { link, role, blobs } => return C::offer(&ctx, link, role, blobs),
            Op::Withdraw(withdrawn) => return C::withdraw(&ctx, withdrawn),
            Op::Answer { message, answered } => return C::answer(&ctx, message, answered),
        };
        ctx.set_return_data(abi::encode(&number));
        Ok(())
    })
}

pub fn answer<C: Crosspond>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Link { link, role } => Reply::Link(C::link(ctx, link, role)?),
        Query::Links {
            which,
            after,
            limit,
        } => Reply::Links(C::links(ctx, which, after, limit)?),
        Query::Here => Reply::Here(C::here(ctx)?),
        Query::Sender { message, role } => Reply::Sender(C::sender(ctx, message, &role)?),
    })
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

pub fn send(ctx: &ExecCtx, packet: Packet) -> Result<MessageId, Error> {
    call(ctx, &Op::Send(packet))
}

/// Sends a packet and waits for its number on the link.
pub async fn sent(ctx: &Ctx, packet: Packet) -> Result<u64, Error> {
    abi::decode(&wait(ctx, &Op::Send(packet)).await?).map_err(program::kernel::error_from)
}

/// The request an answer to [`try_request`] names.
pub fn asked(answered: &[u8]) -> Result<Request, Error> {
    abi::decode(answered).map_err(program::kernel::error_from)
}

pub fn offer(
    ctx: &ExecCtx,
    link: LinkId,
    role: &str,
    blobs: Vec<(BlobId, u64)>,
) -> Result<(), Error> {
    let role = role.to_owned();
    call(ctx, &Op::Offer { link, role, blobs }).map(drop)
}

pub fn request(ctx: &ExecCtx, wanted: Wanted) -> Result<(), Error> {
    call(ctx, &Op::Request(wanted)).map(drop)
}

/// The same, whose number or refusal comes to the caller's own `reply`.
pub fn try_request(ctx: &ExecCtx, wanted: Wanted) -> Result<MessageId, Error> {
    let crosspond = filler::<Op>(ctx)?;
    Ok(wanted_of(ctx, crosspond, &Op::Request(wanted)))
}

pub fn withdraw_offers(
    ctx: &ExecCtx,
    link: LinkId,
    role: &str,
    blobs: Vec<BlobId>,
) -> Result<(), Error> {
    let role = role.to_owned();
    let withdrawn = Withdrawn::Offered { link, role, blobs };
    call(ctx, &Op::Withdraw(withdrawn)).map(drop)
}

/// Lets a request go. One that ended a moment before is refused, which the caller's `reply` hears
/// and which undoes nothing.
pub fn withdraw_request(ctx: &ExecCtx, request: Request) -> Result<(), Error> {
    let withdrawn = Withdrawn::Asked(request);
    wanted_of(ctx, filler::<Op>(ctx)?, &Op::Withdraw(withdrawn));
    Ok(())
}

/// Says, while a packet runs, that its answer comes later, by [`answer_now`].
pub fn answer_later(ctx: &ExecCtx, message: u64) -> Result<(), Error> {
    let answered = Answered::Later;
    call(ctx, &Op::Answer { message, answered }).map(drop)
}

/// Answers a packet whose run said the answer comes later. One whose link closed meanwhile is gone,
/// which the caller's `reply` hears.
pub fn answer_now(
    ctx: &ExecCtx,
    message: u64,
    result: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let answered = Answered::Now(result);
    wanted_of(ctx, filler::<Op>(ctx)?, &Op::Answer { message, answered });
    Ok(())
}

fn asked_of(ctx: &QueryCtx, link: LinkId, role: Option<String>) -> Result<Option<Linked>, Error> {
    match ask::<Op>(ctx, &Query::Link { link, role })? {
        Reply::Link(linked) => Ok(linked),
        other => Err(unread(ctx, "Link", &other)),
    }
}

fn unread(ctx: &QueryCtx, asked: &str, reply: &Reply) -> Error {
    unexpected_reply(&seated(ctx).unwrap_or_default(), asked, reply)
}

pub fn link(ctx: &QueryCtx, link: LinkId) -> Result<Option<Link>, Error> {
    Ok(asked_of(ctx, link, None)?.map(|linked| linked.link))
}

/// What the network at the other end is called here ([`Linked::called`]).
pub fn called(ctx: &QueryCtx, id: LinkId) -> Result<Option<String>, Error> {
    if seated(ctx).is_none() {
        return Ok(None);
    }
    Ok(asked_of(ctx, id, None)?.and_then(|linked| linked.called))
}

pub fn is_open(ctx: &QueryCtx, id: LinkId) -> Result<bool, Error> {
    Ok(link(ctx, id)?.is_some_and(|row| !row.closed))
}

pub fn hears_changed_keys(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    Ok(asked_of(ctx, link, None)?.is_some_and(|linked| linked.hears_changed_keys))
}

/// The versions of the role's protocol the other end proved it speaks.
pub fn speaks(ctx: &QueryCtx, link: LinkId, role: &str) -> Result<Option<Vec<Version>>, Error> {
    let linked = asked_of(ctx, link, Some(role.to_owned()))?;
    Ok(linked.and_then(|linked| linked.speaks))
}

/// What lets the other end use a role here ([`Linked::opened_by`]).
pub fn opened_by(ctx: &QueryCtx, link: LinkId, role: &str) -> Result<Option<OpenedBy>, Error> {
    let linked = asked_of(ctx, link, Some(role.to_owned()))?;
    Ok(linked.and_then(|linked| linked.opened_by))
}

/// Refuses what waits for the other end's program of a role to speak here while it can't: the link
/// is closed or not confirmed yet, or nothing here lets that program speak ([`Linked::opened_by`]),
/// and then what it sends is turned away and only its own network hears of that.
pub fn needs_role_open(ctx: &QueryCtx, id: LinkId, role: &str) -> Result<(), Error> {
    let linked = asked_of(ctx, id, Some(role.to_owned()))?.ok_or_else(|| {
        not_found(format!(
            "this network has no link {id}: crosspond's Links lists them"
        ))
    })?;
    let Link {
        name,
        network,
        peer,
        closed,
        ..
    } = linked.link;
    if closed {
        return Err(wrong_state(format!(
            "link {id} to {name} is closed for good: crosspond's Links lists the open ones"
        )));
    }
    if peer.is_none() {
        return Err(Error::new(
            code::NOT_YET,
            format!(
                "link {id} to {name} is not confirmed yet: {name} has yet to link back, which its own people do, or the two networks do not reach each other, which Link's refused then says. Until then nothing can be asked over it. What was decided here of {name} with crosspond's Decide is carried out as it links back, so nobody has to sign that again"
            ),
        ));
    }
    if linked.opened_by.is_some() {
        return Ok(());
    }
    let network = abi::hex(&network);
    let env = ctx.env();
    let links = env.role(abi::role::CROSSPOND)?;
    Err(wrong_state(format!(
        "the role {role} is shut here to {name} (network {network}), at the other end of link {id}, so what this asks of it would never come in. Whom crosspond's query Holder names opens it first, else the validators' vote: the guide of {links}, which keeps the links, says how, and what {name} may do here from then on"
    )))
}

pub fn links(
    ctx: &QueryCtx,
    which: Which,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Links, Error> {
    let asked = Query::Links {
        which,
        after,
        limit,
    };
    match ask::<Op>(ctx, &asked)? {
        Reply::Links(links) => Ok(links),
        other => Err(unread(ctx, "Links", &other)),
    }
}

/// Every link to `network`, open or closed.
pub fn links_to(ctx: &QueryCtx, network: NetworkId) -> Result<Vec<LinkId>, Error> {
    let mut to_it = Vec::new();
    let mut after = None;
    loop {
        let page = links(ctx, Which::To(network), after, None)?;
        to_it.extend(page.links);
        if page.next.is_none() {
            return Ok(to_it);
        }
        after = page.next;
    }
}

pub fn here(ctx: &QueryCtx) -> Result<Here, Error> {
    match ask::<Op>(ctx, &Query::Here)? {
        Reply::Here(here) => Ok(here),
        other => Err(unread(ctx, "Here", &other)),
    }
}

/// How a duck:// link names this network, where a program fills the role that knows it.
pub fn this_chain(ctx: &QueryCtx) -> Option<ducklink::ChainId> {
    seated(ctx)?;
    let genesis = here(ctx).ok()?.network;
    let label = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    ducklink::ChainId::of(&label, &genesis)
}

/// The link whose network's program of this role sent what runs now; none where one of its accounts
/// did, or nothing that came over a link runs.
pub fn sender(ctx: &ExecCtx, role: &str) -> Result<Option<LinkId>, Error> {
    let crosspond = filler::<Op>(ctx)?;
    let message = match &ctx.env().cause {
        Cause::Message(id) if id.program == crosspond => id.seq,
        _ => return Ok(None),
    };
    let role = role.to_owned();
    match ask::<Op>(ctx, &Query::Sender { message, role })? {
        Reply::Sender(link) => Ok(link),
        other => Err(unread(ctx, "Sender", &other)),
    }
}

pub fn sent_from(ctx: &ExecCtx, role: &str) -> Result<LinkId, Error> {
    sender(ctx, role)?
        .ok_or_else(|| unauthorized(format!("not a delivery from the remote {role} role")))
}

/// Refuses a run no message of the program that keeps the links caused.
pub fn by_the_links_keeper(ctx: &QueryCtx) -> Result<(), Error> {
    ctx.sent_by(&filler::<Op>(ctx)?)
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
