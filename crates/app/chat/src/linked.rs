//! A channel linked to its peer on another network: what an account of this network writes there
//! is sent to the peer in crosspond/messaging, what the peer sends in it runs here as the account
//! identity issued its author, and a mention crosses the link as an account of one end or the other.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, ProgramId, QueryCtx, Reply as Answer, code, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::Refusal;
use crosspond_contract as role;
use identity_contract::{CallsAccount as _, FOREIGN};
use messaging_protocol::{Chunk, Edit, File, Named, Notified, Op as Wire, Post, Sealed, Seats};
use protocol::Protocol as _;

use conversations_contract::foreign::issued;
use conversations_contract::message::{Attachment, every_block};
use conversations_contract::{Block, Carried, Mark, News, Notice, Span, Writing, Written};
pub use conversations_contract::{foreign_of, is_foreign};

use crate::delivery::{self, Sent};
use crate::state::{CHANNELS, MEMBERS, OFFERED, OFFERING, PEERS, channel};
use crate::{
    AccountNumber, BlobId, ChannelRow, LinkId, Op, Peer, Principal, SentWrite, copied_from,
    copy_id, rules,
};

fn copied<'a>(namespace: &str, message_id: &'a str) -> Option<(LinkId, &'a str)> {
    copied_from(message_id).filter(|_| crate::namespace::is_of(message_id, namespace))
}

fn foreign_principal(principal: &Principal) -> bool {
    matches!(principal, Principal::Account(number) if is_foreign(*number))
}

pub(crate) fn crosspond(ctx: &QueryCtx) -> Option<ProgramId> {
    ctx.env().role(abi::role::CROSSPOND).ok().cloned()
}

fn ask(ctx: &QueryCtx, crosspond: &ProgramId, query: &role::Query) -> Result<role::Reply, Error> {
    ctx.query::<role::Query, role::Reply>(crosspond, query)
}

pub(crate) fn link_of(
    ctx: &QueryCtx,
    crosspond: &ProgramId,
    link: LinkId,
) -> Result<Option<role::Link>, Error> {
    match ask(ctx, crosspond, &role::Query::Link { link })? {
        role::Reply::Link(row) => Ok(row),
        other => Err(unexpected_reply(crosspond, "Link", &other)),
    }
}

fn mentions(blocks: &[Block]) -> impl Iterator<Item = &Principal> {
    let spans = conversations_contract::every_block(blocks).flat_map(Block::spans);
    (spans.flat_map(|span| &span.marks)).filter_map(|mark| match mark {
        Mark::Mention(principal) => Some(principal),
        _ => None,
    })
}

fn unmarked(span: &Span) -> Span {
    let marks = (span.marks.iter())
        .filter(|mark| !matches!(mark, Mark::Mention(_)))
        .cloned()
        .collect();
    Span {
        text: span.text.clone(),
        marks,
    }
}

fn mentioning(span: &Span, principal: Principal, text: String) -> Span {
    let marks = (span.marks.iter())
        .map(|mark| match mark {
            Mark::Mention(_) => Mark::Mention(principal.clone()),
            other => other.clone(),
        })
        .collect();
    Span { text, marks }
}

fn mention_of(span: &Span) -> Option<&Principal> {
    span.marks.iter().find_map(|mark| match mark {
        Mark::Mention(principal) => Some(principal),
        _ => None,
    })
}

fn respanned(blocks: &[Block], mut span: impl FnMut(&Span) -> Span) -> Vec<Block> {
    let mut spans = |held: Vec<Span>| -> Vec<Span> { held.iter().map(&mut span).collect() };
    (blocks.iter())
        .map(|block| block.clone().respanned(&mut spans))
        .collect()
}

pub(crate) fn admitted(ctx: &QueryCtx, sender: &Principal, op: &Op) -> Result<(), Error> {
    match (sender, op) {
        (sender, _) if foreign_principal(sender) => Err(unauthorized(
            "a user of another network writes here only through crosspond/messaging, in a channel linked to their own network",
        )),
        (
            _,
            Op::SetMembership {
                channel_id,
                principal,
                member: true,
            },
        ) if foreign_principal(principal) => confined(ctx, channel_id, principal),
        _ => Ok(()),
    }
}

pub(crate) fn nameable(
    ctx: &QueryCtx,
    channel_id: &str,
    account: AccountNumber,
) -> Result<bool, Error> {
    if !is_foreign(account) {
        return Ok(true);
    }
    let Some(peer) = PEERS.get(ctx, &channel_id.to_owned())? else {
        return Ok(false);
    };
    Ok(foreign_of(ctx, account)?.is_some_and(|(link, _)| link == peer.link))
}

fn confined(ctx: &QueryCtx, channel_id: &str, principal: &Principal) -> Result<(), Error> {
    let Principal::Account(account) = principal else {
        return Ok(());
    };
    match nameable(ctx, channel_id, *account)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "#{channel_id} is not linked to the network of {account}: a user of another network is named and seated only in a channel linked to their own network"
        ))),
    }
}

fn open_link(ctx: &QueryCtx, crosspond: &ProgramId, link: LinkId) -> Result<role::Link, Error> {
    let Some(row) = link_of(ctx, crosspond, link)? else {
        return Err(not_found(format!(
            "crosspond holds no link {link}: name a link crosspond keeps open"
        )));
    };
    if row.closed {
        return Err(wrong_state(format!(
            "crosspond's link {link} to {} is closed: nothing more is sent there",
            row.name
        )));
    }
    Ok(row)
}

pub(crate) struct Direct {
    pub(crate) id: String,
    pub(crate) peer: Peer,
    pub(crate) name: String,
}

pub(crate) fn direct_peer(
    ctx: &QueryCtx,
    account: AccountNumber,
    counterpart: AccountNumber,
) -> Result<Direct, Error> {
    let Some((link, theirs)) = foreign_of(ctx, counterpart)? else {
        return Err(invalid(format!(
            "account {counterpart} is no account of another network: open a direct room with it by CreateDmChannel"
        )));
    };
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let row = open_link(ctx, &crosspond, link)?;
    let Some(peer_link) = row.peer else {
        return Err(wrong_state(format!(
            "crosspond's link {link} to {} is not confirmed yet: it names no link there to send over",
            row.name
        )));
    };
    Ok(Direct {
        id: crate::foreign_dm_channel_id(account, theirs, link),
        peer: Peer {
            link,
            channel_id: crate::foreign_dm_channel_id(theirs, account, peer_link),
        },
        name: ctx.called(counterpart)?,
    })
}

pub(crate) fn link(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &str,
    peer: Option<Peer>,
) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    rules::not_dm(&room)?;
    if let Some(peer) = &peer {
        rules::id("the peer's channel_id", &peer.channel_id)?;
        let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
        open_link(ctx, &crosspond, peer.link)?;
    }
    crate::ops::touch_channel_for_policy(ctx, &room);
    let unlinked = peer.is_none();
    match &peer {
        Some(peer) => PEERS.put(ctx, &room.id, peer),
        None => PEERS.remove(ctx, &room.id),
    }
    withdraw_offers(ctx, &room.id, None)?;
    if unlinked {
        return Ok(());
    }
    match sender {
        Principal::Account(account) if !is_foreign(*account) => {
            seats_page(ctx, &room.id, *account, None, true)
        }
        _ => Ok(()),
    }
}

pub(crate) fn withdraw_offers(
    ctx: &ExecCtx,
    channel_id: &str,
    after: Option<String>,
) -> Result<(), Error> {
    let room = channel_id.to_owned();
    let linked = PEERS.get(ctx, &room)?.map(|peer| peer.link);
    let page = u64::from(role::MAX_PAGE);
    let scan = OFFERED.prefix_of(&room).limit(page);
    let scan = match after {
        Some(after) => scan.after(OFFERED.key(&(room.clone(), after))),
        None => scan,
    };
    let rows = OFFERED.scan(ctx, scan)?;
    let whole_page = rows.len() as u64 == page;
    let last = rows.last().map(|((_, message_id), _)| message_id.clone());
    let stale: Vec<String> = (rows.iter())
        .filter(|(_, (link, _))| linked != Some(*link))
        .map(|((_, message_id), _)| message_id.clone())
        .collect();
    for message_id in stale {
        attach(ctx, &room, &message_id, None)?;
    }
    if whole_page {
        let next = Op::WithdrawOffers {
            channel_id: room,
            after: last,
        };
        scheduler_contract::again_next_block(ctx, &next)?;
    }
    Ok(())
}

fn attach(
    ctx: &ExecCtx,
    channel_id: &str,
    message_id: &str,
    now: Option<(LinkId, &[File])>,
) -> Result<(), Error> {
    let at = (channel_id.to_owned(), message_id.to_owned());
    let offering = |link: LinkId, sha256: &Vec<u8>| {
        let (room, message) = at.clone();
        (link, sha256.clone(), room, message)
    };
    let port = Wire::ROLE;
    let before = OFFERED.get(ctx, &at)?;
    OFFERED.remove(ctx, &at);
    if let Some((link, held)) = &before {
        for sha256 in held {
            OFFERING.remove(ctx, &offering(*link, sha256));
        }
    }
    if let Some((link, files)) = now {
        let chunks: Vec<&Chunk> = files.iter().flat_map(|file| &file.chunks).collect();
        let held: Vec<Vec<u8>> = chunks.iter().map(|chunk| chunk.sha256.to_vec()).collect();
        if !held.is_empty() {
            for sha256 in &held {
                OFFERING.insert(ctx, &offering(link, sha256));
            }
            OFFERED.put(ctx, &at, &(link, held));
            let offer = role::Op::Offer {
                link,
                port: port.to_owned(),
                blobs: (chunks.iter())
                    .map(|chunk| (BlobId::Sha256(chunk.sha256), chunk.len))
                    .collect(),
            };
            ctx.emit(ctx.env().role(abi::role::CROSSPOND)?, &offer, Answer::None);
        }
    }
    let Some((link, held)) = before else {
        return Ok(());
    };
    let mut let_go = Vec::new();
    for sha256 in held {
        let attached = OFFERING.prefix_of(&(link, sha256.clone())).limit(1);
        let free = OFFERING.scan(ctx, attached)?.is_empty();
        if let (true, Ok(sha256)) = (free, <[u8; 32]>::try_from(sha256)) {
            let_go.push(BlobId::Sha256(sha256));
        }
    }
    if !let_go.is_empty() {
        let withdraw = role::Op::Withdraw {
            link,
            port: port.to_owned(),
            blobs: let_go,
        };
        ctx.emit(
            ctx.env().role(abi::role::CROSSPOND)?,
            &withdraw,
            Answer::None,
        );
    }
    Ok(())
}

fn seats_after(
    ctx: &QueryCtx,
    channel_id: &str,
    after: Option<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let id = channel_id.to_owned();
    let mut range = MEMBERS.prefix_of(&id);
    if let Some(after) = after {
        range = range.after(MEMBERS.key(&(id.clone(), Principal::Account(after))));
    }
    let page = u64::from(role::MAX_PAGE);
    let rows = MEMBERS.scan(ctx, range.limit(page))?;
    Ok(rows
        .into_iter()
        .filter_map(|((_, principal), _)| match principal {
            Principal::Account(number) if !is_foreign(number) => Some(number),
            _ => None,
        })
        .collect())
}

pub(crate) fn seats_page(
    ctx: &ExecCtx,
    channel_id: &str,
    account: AccountNumber,
    after: Option<AccountNumber>,
    first: bool,
) -> Result<(), Error> {
    let seated = seats_after(ctx, channel_id, after)?;
    if seated.is_empty() {
        return Ok(());
    }
    let seats = Seats {
        first,
        seated: seated.clone(),
        risen: Vec::new(),
    };
    let after = seated.last().copied().unwrap_or(account);
    let page = Sent::SeatsPage { account, after };
    send_seats(ctx, channel_id, account, seats, seated, page)
}

pub(crate) fn seat_changed(
    ctx: &ExecCtx,
    channel_id: &str,
    principal: &Principal,
    seated: bool,
) -> Result<(), Error> {
    let Principal::Account(account) = principal else {
        return Ok(());
    };
    if is_foreign(*account) {
        return Ok(());
    }
    let (seats, about) = match seated {
        true => (
            Seats {
                first: false,
                seated: vec![*account],
                risen: Vec::new(),
            },
            vec![*account],
        ),
        false => (
            Seats {
                first: false,
                seated: Vec::new(),
                risen: vec![*account],
            },
            Vec::new(),
        ),
    };
    let seat = Sent::Write(SentWrite::Seat { account: *account });
    send_seats(ctx, channel_id, *account, seats, about, seat)
}

fn send_seats(
    ctx: &ExecCtx,
    channel_id: &str,
    account: AccountNumber,
    seats: Seats,
    about: Vec<AccountNumber>,
    sent: Sent,
) -> Result<(), Error> {
    let Some(peer) = PEERS.get(ctx, &channel_id.to_owned())? else {
        return Ok(());
    };
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let confirmed = link_of(ctx, &crosspond, peer.link)?.is_some_and(|row| row.peer.is_some());
    if !confirmed {
        return Ok(());
    }
    let Seats {
        first,
        seated,
        risen,
    } = seats;
    let to_peer = ToPeer {
        channel_id,
        link: peer.link,
        account,
        op: Wire::Seats {
            room: peer.channel_id,
            first,
            seated,
            risen,
        },
        sent,
        about,
    };
    to_peer.send(ctx, &crosspond)
}

fn seats_from(ctx: &ExecCtx, channel_id: &str, link: LinkId, seats: Seats) -> Result<(), Error> {
    let Seats {
        first,
        seated,
        risen,
    } = seats;
    let room = channel(ctx, channel_id)?;
    let seated_here = match room.members_only() {
        true => Vec::new(),
        false => seated,
    };
    for theirs in seated_here {
        if let Some(here) = issued(ctx, link, theirs)? {
            crate::ops::seat(ctx, &room.id, Principal::Account(here))?;
        }
    }
    for theirs in risen {
        if let Some(here) = issued(ctx, link, theirs)? {
            crate::ops::unseat(ctx, &room, Principal::Account(here))?;
        }
    }
    let restarts_as = match (first, &room.owner) {
        (true, Principal::Account(owner)) => Some(*owner),
        _ => None,
    };
    if let Some(owner) = restarts_as {
        seats_page(ctx, &room.id, owner, None, false)?;
    }
    Ok(())
}

pub(crate) fn peer(ctx: &QueryCtx, channel_id: &str) -> Result<Option<Peer>, Error> {
    PEERS.get(ctx, &channel_id.to_owned())
}

struct Sending<'a> {
    channel_id: &'a str,
    crosspond: ProgramId,
    peer: Peer,
    here: String,
    account: AccountNumber,
    kept: String,
}

fn sending<'a>(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &'a str,
) -> Result<Option<Sending<'a>>, Error> {
    let Principal::Account(account) = sender else {
        return Ok(None);
    };
    if is_foreign(*account) {
        return Ok(None);
    }
    let Some(peer) = PEERS.get(ctx, &channel_id.to_owned())? else {
        return Ok(None);
    };
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    Ok(Some(Sending {
        channel_id,
        crosspond,
        peer,
        here: String::from_utf8_lossy(&ctx.env().chain_id).into_owned(),
        account: *account,
        kept: crate::discussed::kept(ctx)?,
    }))
}

impl Sending<'_> {
    fn named(&self, message_id: &str) -> Option<Named> {
        match copied(&self.kept, message_id) {
            Some((link, id)) if link == self.peer.link => Some(Named::Here(id.to_owned())),
            Some(_) => None,
            None => Some(Named::There(message_id.to_owned())),
        }
    }

    fn blocks(&self, ctx: &QueryCtx, blocks: &[Block]) -> Result<Vec<Block>, Error> {
        let mut afar = BTreeMap::new();
        for principal in mentions(blocks) {
            if let Principal::Account(number) = principal
                && is_foreign(*number)
                && !afar.contains_key(number)
            {
                afar.insert(*number, foreign_of(ctx, *number)?);
            }
        }
        Ok(respanned(blocks, |span| match mention_of(span) {
            Some(Principal::Account(number)) if !is_foreign(*number) => {
                let text = format!("@{number}@{}", self.here);
                mentioning(span, Principal::Account(FOREIGN | number), text)
            }
            Some(Principal::Account(number)) => match afar.get(number).copied().flatten() {
                Some((link, theirs)) if link == self.peer.link => {
                    mentioning(span, Principal::Account(theirs), format!("<@{theirs}>"))
                }
                _ => unmarked(span),
            },
            Some(Principal::Root) | None => span.clone(),
        }))
    }

    fn send(
        self,
        ctx: &ExecCtx,
        op: Wire,
        sent: Sent,
        about: Vec<AccountNumber>,
    ) -> Result<(), Error> {
        let to_peer = ToPeer {
            channel_id: self.channel_id,
            link: self.peer.link,
            account: self.account,
            op,
            sent,
            about,
        };
        to_peer.send(ctx, &self.crosspond)
    }
}

pub(crate) struct ToPeer<'a> {
    pub(crate) channel_id: &'a str,
    pub(crate) link: LinkId,
    pub(crate) account: AccountNumber,
    pub(crate) op: Wire,
    pub(crate) sent: Sent,
    pub(crate) about: Vec<AccountNumber>,
}

impl ToPeer<'_> {
    fn send(self, ctx: &ExecCtx, crosspond: &ProgramId) -> Result<(), Error> {
        if let Some(refusal) = self.carried_nowhere(ctx, crosspond)? {
            return delivery::became(ctx, self.channel_id, self.sent, self.link, Err(refusal));
        }
        self.go(ctx)
    }

    pub(crate) fn go(self, ctx: &ExecCtx) -> Result<(), Error> {
        if let Sent::Post(message_id) | Sent::Write(SentWrite::Edit { message_id }) = &self.sent {
            let files = attached(&self.op);
            attach(ctx, self.channel_id, message_id, Some((self.link, files)))?;
        }
        let told = delivery::told(self.channel_id, &self.sent);
        messaging_protocol::send(ctx, self.link, &self.op, self.account, told, self.about)?;
        Ok(())
    }

    pub(crate) fn carried_nowhere(
        &self,
        ctx: &QueryCtx,
        crosspond: &ProgramId,
    ) -> Result<Option<Refusal>, Error> {
        let Some(link) = link_of(ctx, crosspond, self.link)? else {
            return Ok(None);
        };
        let (reason, why) = match (link.closed, link.peer) {
            (true, _) => (code::WRONG_STATE, "is closed"),
            (false, None) => (code::NOT_YET, "is not confirmed yet"),
            (false, Some(_)) => return Ok(None),
        };
        let sentence = format!("the link to {} {why}", link.name);
        Ok(Some(Refusal::new(reason, sentence)))
    }
}

fn attached(op: &Wire) -> &[File] {
    match op {
        Wire::Post { files, .. } | Wire::Edit { files, .. } => files,
        _ => &[],
    }
}

struct FromAfar {
    link: LinkId,
    author: Principal,
    room: String,
    kept: String,
}

pub(crate) fn enters(ctx: &ExecCtx, peer: &protocol::Peer, room: &str) -> Result<(), Error> {
    writes_in(ctx, peer, room)?;
    if let Some((account, _, _)) = crate::foreign_dm_peers(room) {
        crate::ops::open_from_afar(ctx, room, account, peer.here)?;
    }
    let pond_to_open = crate::pond_link(room).filter(|_| !CHANNELS.has(ctx, &room.to_owned()));
    match pond_to_open {
        Some(link) => open_pond(ctx, link),
        None => Ok(()),
    }
}

impl FromAfar {
    fn sent_by(ctx: &ExecCtx, peer: &protocol::Peer, room: String) -> Result<FromAfar, Error> {
        enters(ctx, peer, &room)?;
        Ok(FromAfar {
            link: peer.link,
            author: Principal::Account(peer.here),
            room,
            kept: crate::discussed::kept(ctx)?,
        })
    }

    fn copy_of(&self, message_id: &str) -> String {
        copy_id(&self.kept, self.link, message_id)
    }

    fn id_here(&self, named: Named) -> String {
        match named {
            Named::Here(id) => id,
            Named::There(id) => self.copy_of(&id),
        }
    }

    fn arrive(self, ctx: &ExecCtx, write: Carried, files: Vec<File>) -> Result<(), Error> {
        crate::arriving::arrive(ctx, &self.room, self.link, &self.author, write, files)
    }
}

impl messaging_protocol::Messaging for crate::Chat {
    fn post(ctx: &ExecCtx, peer: &protocol::Peer, room: String, post: Post) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        let write = Carried::Post {
            thread: post.thread.map(|root| from.id_here(root)),
            message_id: from.copy_of(&post.message_id),
            blocks: received(ctx, from.link, post.blocks)?,
        };
        from.arrive(ctx, write, post.files)
    }

    fn notify(
        ctx: &ExecCtx,
        peer: &protocol::Peer,
        room: String,
        notified: Notified,
    ) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        let write = Carried::Notify {
            thread: notified.thread.map(|root| from.id_here(root)),
            message_id: from.copy_of(&notified.message_id),
            notice: notified.notice,
            text: None,
        };
        from.arrive(ctx, write, Vec::new())
    }

    fn edit(ctx: &ExecCtx, peer: &protocol::Peer, room: String, edit: Edit) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        let write = Carried::Edit {
            message_id: from.id_here(edit.message),
            blocks: received(ctx, from.link, edit.blocks)?,
            base_rev: edit.base_rev,
        };
        from.arrive(ctx, write, edit.files)
    }

    fn delete(
        ctx: &ExecCtx,
        peer: &protocol::Peer,
        room: String,
        message: Named,
    ) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        let write = Carried::Delete {
            message_id: from.id_here(message),
        };
        from.arrive(ctx, write, Vec::new())
    }

    fn react(
        ctx: &ExecCtx,
        peer: &protocol::Peer,
        room: String,
        message: Named,
        emoji: String,
        on: bool,
    ) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        let write = Carried::React {
            message_id: from.id_here(message),
            emoji,
            on,
        };
        from.arrive(ctx, write, Vec::new())
    }

    fn seats(
        ctx: &ExecCtx,
        peer: &protocol::Peer,
        room: String,
        seats: Seats,
    ) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        seats_from(ctx, &from.room, from.link, seats)
    }

    fn news(ctx: &ExecCtx, peer: &protocol::Peer, room: String, news: News) -> Result<(), Error> {
        crate::sealing::hear(ctx, peer, &room, news)
    }

    fn sealed(
        ctx: &ExecCtx,
        peer: &protocol::Peer,
        room: String,
        sealed: Sealed,
    ) -> Result<(), Error> {
        let from = FromAfar::sent_by(ctx, peer, room)?;
        let write = Carried::Sealed {
            thread: sealed.thread.map(|root| from.id_here(root)),
            message_id: from.copy_of(&sealed.message_id),
            message: sealed.message,
        };
        crate::arriving::relay(ctx, &from.room, &from.author, write, Answer::None);
        Ok(())
    }
}

fn files_of(ctx: &QueryCtx, blocks: &[Block]) -> Result<Vec<File>, Error> {
    let mut files = Vec::new();
    for block in every_block(blocks) {
        let Block::Attachment(attached) = block else {
            continue;
        };
        if let Some(file) = file_of(ctx, attached)? {
            files.push(file);
        }
    }
    Ok(files)
}

fn file_of(ctx: &QueryCtx, attached: &Attachment) -> Result<Option<File>, Error> {
    let asked = conversations_contract::Query::Attached {
        path: attached.path.clone(),
        snapshot: attached.snapshot,
    };
    let conversations = conversations_contract::PROGRAM;
    let object = match ctx.query(conversations, &asked)? {
        conversations_contract::Reply::Attached(object) => object,
        other => return Err(unexpected_reply(conversations, "Attached", &other)),
    };
    let Some(file) = object else {
        return Ok(None);
    };
    let asked = files_contract::Query::Spans {
        file,
        offset: 0,
        len: u64::MAX,
    };
    let held = match ctx.query(files_contract::PROGRAM, &asked)? {
        files_contract::Reply::Spans(Some(held)) => held,
        files_contract::Reply::Spans(None) => return Ok(None),
        other => return Err(unexpected_reply(files_contract::PROGRAM, "Spans", &other)),
    };
    let mut chunks = Vec::new();
    for files_contract::Span { blob, len, .. } in held.spans {
        let BlobId::Sha256(sha256) = blob else {
            return Ok(None);
        };
        if ctx.blob_stat(blob).is_none() {
            return Ok(None);
        }
        chunks.push(Chunk { sha256, len });
    }
    Ok(Some(File {
        path: attached.path.clone(),
        snapshot: attached.snapshot,
        size: held.size,
        chunks,
    }))
}

fn received(ctx: &QueryCtx, link: LinkId, blocks: Vec<Block>) -> Result<Vec<Block>, Error> {
    let mut here = BTreeMap::new();
    for principal in mentions(&blocks) {
        if let Principal::Account(number) = principal
            && is_foreign(*number)
            && !here.contains_key(number)
        {
            here.insert(*number, issued(ctx, link, number & !FOREIGN)?);
        }
    }
    Ok(respanned(&blocks, |span| match mention_of(span) {
        Some(Principal::Account(number)) if is_foreign(*number) => {
            match here.get(number).copied().flatten() {
                Some(issued) => mentioning(span, Principal::Account(issued), span.text.clone()),
                None => unmarked(span),
            }
        }
        _ => span.clone(),
    }))
}

pub(crate) fn by_crosspond(ctx: &QueryCtx) -> Option<ProgramId> {
    let bound = crosspond(ctx)?;
    let sent = matches!(&ctx.env().origin, ::program::Origin::Program(sender) if *sender == bound);
    sent.then_some(bound)
}

pub(crate) fn pond(
    ctx: &ExecCtx,
    sender: &Principal,
    greeting: Vec<Block>,
    link: LinkId,
) -> Result<(), Error> {
    let Some(crosspond) = by_crosspond(ctx) else {
        return Err(unauthorized(
            "only crosspond opens a link's pond room, as its door's welcome",
        ));
    };
    let id = crate::pond_channel_id(link);
    if !CHANNELS.has(ctx, &id) {
        open_pond(ctx, link)?;
    }
    let message_id = crate::namespace::id(&crosspond, &format!("welcome-{link}"));
    crate::discussed::send(
        ctx,
        &conversations_contract::Op::Relay {
            resource: crate::discussed::resource(&id),
            author: sender.clone(),
            write: Carried::Post {
                thread: None,
                message_id,
                blocks: greeting,
            },
        },
    );
    Ok(())
}

pub(crate) fn open_pond(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    if !identity_contract::by_itself(ctx)? {
        let chat = ctx.env().program.clone();
        ctx.emit(chat, &Op::OpenPond { link }, Answer::None);
        return Ok(());
    }
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let row = open_link(ctx, &crosspond, link)?;
    let Some(theirs) = row.peer else {
        return Err(wrong_state(format!(
            "crosspond's link {link} to {} names no link there yet: its pond room opens once it does",
            row.name
        )));
    };
    let id = crate::pond_channel_id(link);
    let peer = Peer {
        link,
        channel_id: crate::pond_channel_id(theirs),
    };
    if let Some(holder) = held_by_another(ctx, &id)? {
        return kept_as_its_holder_has_it(ctx, &id, &peer, &holder);
    }
    let owner = holder_of_links(ctx, &crosspond)?;
    let name = format!("pond/{}-{}", row.name, first_eight_hex_digits(&row.network));
    crate::ops::open_pond(ctx, &owner, &id, name)?;
    PEERS.put(ctx, &id, &peer);
    record_handed_to(ctx, &id, &owner)
}

fn held_by_another(ctx: &ExecCtx, id: &str) -> Result<Option<ownership_contract::Party>, Error> {
    let chat = ownership_contract::Party::Account(ctx.sender_account()?);
    let owner = ownership_contract::recorded_owner(ctx, crate::owned_key(id))?;
    Ok(owner.filter(|owner| *owner != chat))
}

fn kept_as_its_holder_has_it(
    ctx: &ExecCtx,
    id: &String,
    peer: &Peer,
    holder: &ownership_contract::Party,
) -> Result<(), Error> {
    if PEERS.get(ctx, id)?.as_ref() == Some(peer) {
        return Ok(());
    }
    let link = format!(
        "a Link of {id} to {} over link {}",
        peer.channel_id, peer.link
    );
    let next = ownership_contract::signer::asked_to_sign(ctx, holder, &link)?;
    Err(unauthorized(format!(
        "{id} is open already, not linked to its peer, and {holder} holds it: whoever may rename a room links it. {next}"
    )))
}

fn holder_of_links(ctx: &QueryCtx, crosspond: &ProgramId) -> Result<Principal, Error> {
    let holder = match ask(ctx, crosspond, &role::Query::Holder)? {
        role::Reply::Holder(holder) => holder,
        other => return Err(unexpected_reply(crosspond, "Holder", &other)),
    };
    Ok(match holder {
        role::Holder::Vote => Principal::Root,
        role::Holder::Account(account) => Principal::Account(account),
        role::Holder::Accounts(accounts) => accounts
            .first()
            .map_or(Principal::Root, |first| Principal::Account(*first)),
    })
}

fn first_eight_hex_digits(network: &[u8]) -> String {
    network
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn record_handed_to(ctx: &ExecCtx, id: &str, owner: &Principal) -> Result<(), Error> {
    let ownership_role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let to = match owner {
        Principal::Account(account) => ownership_contract::Party::Account(*account),
        Principal::Root => ownership_contract::Party::Vote,
    };
    let transfer = ownership_contract::Op::Transfer {
        program: ctx.env().program.clone(),
        key: crate::owned_key(id),
        to,
    };
    ctx.emit(ownership_role, &transfer, Answer::None);
    Ok(())
}

pub(crate) fn send_on(
    ctx: &ExecCtx,
    room: &ChannelRow,
    written: &Written,
    writing: &Writing,
) -> Result<(), Error> {
    let posted = matches!(writing, Writing::Posted { .. });
    if posted && !foreign_principal(&written.author) {
        fenced(ctx, written)?;
    }
    if matches!(writing, Writing::Deleted) {
        attach(ctx, &room.id, &written.message_id, None)?;
    }
    let Some(sending) = sending(ctx, &written.author, &room.id)? else {
        return Ok(());
    };
    let message_id = written.message_id.clone();
    let link = sending.peer.link;
    let there = sending.peer.channel_id.clone();
    let (op, sent) = match writing {
        Writing::Posted {
            thread,
            blocks,
            notice,
            ..
        } => {
            let thread = match thread {
                Some(root) => match sending.named(root) {
                    Some(root) => Some(root),
                    None => return Ok(()),
                },
                None => None,
            };
            delivery::owed(ctx, &room.id, &message_id);
            let Some(blocks) = &blocks.read() else {
                return unsendable(ctx, room, link, Sent::Post(message_id));
            };
            let sealed = crate::sealing::body_of(ctx, &room.id, written.seq, blocks)?;
            let op = match (sealed, notice, blocks.first()) {
                (Some(message), ..) => Wire::Sealed {
                    room: there,
                    message_id: message_id.clone(),
                    thread,
                    message,
                },
                (None, true, Some(Block::Notice(notice))) => Wire::Notify {
                    room: there,
                    message_id: message_id.clone(),
                    thread,
                    notice: Notice {
                        concerns: Vec::new(),
                        ..notice.clone()
                    },
                },
                (None, ..) => Wire::Post {
                    room: there,
                    message_id: message_id.clone(),
                    thread,
                    blocks: sending.blocks(ctx, blocks)?,
                    files: files_of(ctx, blocks)?,
                },
            };
            let post = Sent::Post(message_id);
            return sending.send(ctx, op, post, local_mentions(blocks));
        }
        Writing::Edited { blocks, base_rev } => {
            let Some(message) = sending.named(&written.message_id) else {
                return Ok(());
            };
            let sent = Sent::Write(SentWrite::Edit { message_id });
            let Some(blocks) = &blocks.read() else {
                return unsendable(ctx, room, link, sent);
            };
            let about = local_mentions(blocks);
            let edit = Wire::Edit {
                room: there,
                message,
                blocks: sending.blocks(ctx, blocks)?,
                base_rev: *base_rev,
                files: files_of(ctx, blocks)?,
            };
            return sending.send(ctx, edit, sent, about);
        }
        Writing::Deleted => {
            let Some(message) = sending.named(&written.message_id) else {
                return Ok(());
            };
            let deleted = SentWrite::Delete { message_id };
            let delete = Wire::Delete {
                room: there,
                message,
            };
            (delete, deleted)
        }
        Writing::Reacted { emoji, on } => {
            let Some(message) = sending.named(&written.message_id) else {
                return Ok(());
            };
            let reacted = SentWrite::Reaction {
                message_id,
                account: sending.account,
                emoji: emoji.clone(),
            };
            let react = Wire::React {
                room: there,
                message,
                emoji: emoji.clone(),
                on: *on,
            };
            (react, reacted)
        }
    };
    sending.send(ctx, op, Sent::Write(sent), Vec::new())
}

fn local_mentions(blocks: &[Block]) -> Vec<AccountNumber> {
    let mut about = Vec::new();
    for principal in mentions(blocks) {
        let Principal::Account(number) = principal else {
            continue;
        };
        let local_and_new = !is_foreign(*number) && !about.contains(number);
        if local_and_new {
            about.push(*number);
        }
    }
    about
}

fn unsendable(ctx: &ExecCtx, room: &ChannelRow, link: LinkId, sent: Sent) -> Result<(), Error> {
    let refusal = Refusal::new(
        code::UNSUPPORTED,
        "chat here cannot read a part of this message yet, so it was not sent on",
    );
    delivery::became(ctx, &room.id, sent, link, Err(refusal))
}

fn fenced(ctx: &QueryCtx, written: &Written) -> Result<(), Error> {
    let kept = crate::discussed::kept(ctx)?;
    match copied(&kept, &written.message_id) {
        Some(_) => Err(unauthorized(format!(
            "{} names a message another network sent: only a linked channel's peer writes one",
            written.message_id
        ))),
        None => Ok(()),
    }
}

pub(crate) fn writes_in(
    ctx: &QueryCtx,
    peer: &protocol::Peer,
    channel_id: &str,
) -> Result<(), Error> {
    let link = peer.link;
    let refused = match (
        crate::foreign_dm_peers(channel_id),
        crate::pond_link(channel_id),
    ) {
        (Some((_, dm_link, theirs)), _) if (dm_link, theirs) != (link, peer.account) => format!(
            "{channel_id} is a direct room with account {theirs} over link {dm_link}: only that user writes there from another network"
        ),
        (Some(_), _) => return direct_room_takes(ctx, link, channel_id),
        (None, Some(pond)) if pond != link => format!(
            "{channel_id} is the pond room of link {pond}: only that link writes there from another network"
        ),
        (None, Some(_)) => return Ok(()),
        (None, None) => match PEERS.get(ctx, &channel_id.to_owned())? {
            Some(linked) if linked.link == link => return Ok(()),
            _ => format!(
                "#{channel_id} is not linked over link {link}: only the link its owner linked it to writes there from another network"
            ),
        },
    };
    Err(unauthorized(refused))
}

fn direct_room_takes(ctx: &QueryCtx, link: LinkId, channel_id: &str) -> Result<(), Error> {
    if CHANNELS.has(ctx, &channel_id.to_owned()) {
        return Ok(());
    }
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let asked = role::Query::OpenedBy {
        link,
        role: Wire::ROLE.into(),
    };
    let opened_by = match ask(ctx, &crosspond, &asked)? {
        role::Reply::OpenedBy(opened_by) => opened_by,
        other => return Err(unexpected_reply(&crosspond, "OpenedBy", &other)),
    };
    if opened_by == Some(role::OpenedBy::Name) {
        return Ok(());
    }
    let there = open_link(ctx, &crosspond, link)?.name;
    let here = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    Err(unauthorized(format!(
        "{here} takes no direct messages from {there} yet: write in the room the two networks share, which {here}'s people and agents read. To have direct messages too, ask there: they open once {here} gives {there} the role {} by name, with crosspond's Port",
        Wire::ROLE
    )))
}
