//! A channel linked to its peer on another network: what an account of this network writes there
//! is sent to the peer through crosspond, what the peer sends runs here as the account identity
//! issued its author, and a mention crosses the link as an account of one end or the other.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, ProgramId, QueryCtx, Reply as Answer, code, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::Refusal;
use crosspond_contract as role;
use identity_contract::FOREIGN;
use messaging_protocol::{Chunk, File, Messaging, Named};
use protocol::Protocol;

use conversations_contract::foreign::{foreign_profile, issued};
use conversations_contract::message::{Attachment, every_block};
use conversations_contract::{Block, Carried, Mark, Notice, Span, Writing, Written};
pub use conversations_contract::{foreign_of, is_foreign};

use crate::delivery::{self, Sent};
use crate::state::{CHANNELS, MEMBERS, OFFERED, OFFERING, PEERS, channel};
use crate::{
    AccountNumber, BlobId, ChannelRow, LinkId, Op, Peer, PeerMessage, PeerWrite, Principal,
    SentWrite, rules,
};

pub fn copy_id(namespace: &str, link: LinkId, message_id: &str) -> String {
    let id = format!("{link}:{message_id}");
    crate::namespace::id(namespace, &id)
}

pub fn copied<'a>(namespace: &str, message_id: &'a str) -> Option<(LinkId, &'a str)> {
    let (program, rest) = message_id.split_once(':')?;
    if program != ::program::slug(namespace) {
        return None;
    }
    let (link, id) = rest.split_once(':')?;
    let parsed: LinkId = link.parse().ok()?;
    (parsed.to_string() == link).then_some((parsed, id))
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

fn link_of(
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
        (sender, Op::FromPeer { .. }) if foreign_principal(sender) => Ok(()),
        (sender, _) if foreign_principal(sender) => Err(unauthorized(
            "a user of another network writes here only with the FromPeer a linked channel's peer sends",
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
    let Some((link, theirs, name)) = foreign_profile(ctx, counterpart)? else {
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
        name: format!("{}/{name}", row.name),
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
    let port = <Messaging as Protocol>::ROLE;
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
    let write = PeerWrite::Seats {
        first,
        seated: seated.clone(),
        risen: Vec::new(),
    };
    let after = seated.last().copied().unwrap_or(account);
    let page = Sent::SeatsPage { account, after };
    send_seats(ctx, channel_id, account, write, seated, page)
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
    let (write, about) = match seated {
        true => (
            PeerWrite::Seats {
                first: false,
                seated: vec![*account],
                risen: Vec::new(),
            },
            vec![*account],
        ),
        false => (
            PeerWrite::Seats {
                first: false,
                seated: Vec::new(),
                risen: vec![*account],
            },
            Vec::new(),
        ),
    };
    let seat = Sent::Write(SentWrite::Seat { account: *account });
    send_seats(ctx, channel_id, *account, write, about, seat)
}

fn send_seats(
    ctx: &ExecCtx,
    channel_id: &str,
    account: AccountNumber,
    write: PeerWrite,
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
    let to_peer = ToPeer {
        channel_id,
        peer,
        account,
        write,
        files: Vec::new(),
        sent,
        about,
    };
    to_peer.send(ctx, &crosspond)
}

fn seats_from(
    ctx: &ExecCtx,
    channel_id: &str,
    link: LinkId,
    first: bool,
    seated: Vec<AccountNumber>,
    risen: Vec<AccountNumber>,
) -> Result<(), Error> {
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
    fn named(&self, message_id: &str) -> Option<PeerMessage> {
        match copied(&self.kept, message_id) {
            Some((link, id)) if link == self.peer.link => Some(PeerMessage::Here(id.to_owned())),
            Some(_) => None,
            None => Some(PeerMessage::There(message_id.to_owned())),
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
        write: PeerWrite,
        files: Vec<File>,
        sent: Sent,
        about: Vec<AccountNumber>,
    ) -> Result<(), Error> {
        let to_peer = ToPeer {
            channel_id: self.channel_id,
            peer: self.peer,
            account: self.account,
            write,
            files,
            sent,
            about,
        };
        to_peer.send(ctx, &self.crosspond)
    }
}

struct ToPeer<'a> {
    channel_id: &'a str,
    peer: Peer,
    account: AccountNumber,
    write: PeerWrite,
    files: Vec<File>,
    sent: Sent,
    about: Vec<AccountNumber>,
}

impl ToPeer<'_> {
    fn send(self, ctx: &ExecCtx, crosspond: &ProgramId) -> Result<(), Error> {
        let over = self.peer.link;
        let closed = link_of(ctx, crosspond, over)?.filter(|row| row.closed);
        let Some(link) = closed else {
            return self.carry(ctx, crosspond);
        };
        let sentence = format!("the link to {} is closed", link.name);
        let refusal = Refusal::new(code::WRONG_STATE, sentence);
        delivery::became(ctx, self.channel_id, self.sent, over, Err(refusal))
    }

    fn carry(self, ctx: &ExecCtx, crosspond: &ProgramId) -> Result<(), Error> {
        let ToPeer {
            channel_id,
            peer,
            account,
            write,
            files,
            sent,
            about,
        } = self;
        let told = Some(delivery::told(channel_id, &sent));
        let heard = protocol::heard::<Messaging>(ctx, peer.link)?;
        let speaks_messaging = protocol::chosen::<Messaging>(&heard).is_some();
        if let Sent::Post(message_id) | Sent::Write(SentWrite::Edit { message_id }) = &sent {
            let now = speaks_messaging.then_some((peer.link, &files[..]));
            attach(ctx, channel_id, message_id, now)?;
        }
        if !speaks_messaging {
            let op = Op::FromPeer {
                channel_id: peer.channel_id,
                write,
            };
            let send = role::Op::SendAbout {
                to: peer.link,
                port: crate::ROLE.into(),
                op: abi::encode(&op),
                deadline: None,
                account,
                told,
                about,
            };
            ctx.emit(crosspond.clone(), &send, Answer::None);
            return Ok(());
        }
        let op = written(peer.channel_id, write, files);
        let sending = protocol::Sending {
            link: peer.link,
            op: &op,
            account,
            told,
            about,
        };
        protocol::send::<Messaging>(ctx, sending)?;
        Ok(())
    }
}

fn named_there(message: PeerMessage) -> Named {
    match message {
        PeerMessage::Here(id) => Named::Here(id),
        PeerMessage::There(id) => Named::There(id),
    }
}

fn peer_message(named: Named) -> PeerMessage {
    match named {
        Named::Here(id) => PeerMessage::Here(id),
        Named::There(id) => PeerMessage::There(id),
    }
}

fn written(room: String, write: PeerWrite, files: Vec<File>) -> messaging_protocol::Op {
    use messaging_protocol::Op as Wire;
    match write {
        PeerWrite::Post {
            message_id,
            blocks,
            thread,
        } => Wire::Post {
            room,
            message_id,
            thread: thread.map(named_there),
            blocks,
            files,
        },
        PeerWrite::Notify {
            message_id,
            thread,
            notice,
        } => Wire::Notify {
            room,
            message_id,
            thread: thread.map(named_there),
            notice,
        },
        PeerWrite::Edit {
            message,
            blocks,
            base_rev,
        } => Wire::Edit {
            room,
            message: named_there(message),
            blocks,
            base_rev,
            files,
        },
        PeerWrite::Delete { message } => Wire::Delete {
            room,
            message: named_there(message),
        },
        PeerWrite::React { message, emoji, on } => Wire::React {
            room,
            message: named_there(message),
            emoji,
            on,
        },
        PeerWrite::Seats {
            first,
            seated,
            risen,
        } => Wire::Seats {
            room,
            first,
            seated,
            risen,
        },
    }
}

fn peer_write(op: messaging_protocol::Op) -> (String, PeerWrite, Vec<File>) {
    use messaging_protocol::Op as Wire;
    match op {
        Wire::Post {
            room,
            message_id,
            thread,
            blocks,
            files,
        } => {
            let thread = thread.map(peer_message);
            let write = PeerWrite::Post {
                message_id,
                blocks,
                thread,
            };
            (room, write, files)
        }
        Wire::Notify {
            room,
            message_id,
            thread,
            notice,
        } => {
            let thread = thread.map(peer_message);
            let write = PeerWrite::Notify {
                message_id,
                thread,
                notice,
            };
            (room, write, Vec::new())
        }
        Wire::Edit {
            room,
            message,
            blocks,
            base_rev,
            files,
        } => {
            let message = peer_message(message);
            let write = PeerWrite::Edit {
                message,
                blocks,
                base_rev,
            };
            (room, write, files)
        }
        Wire::Delete { room, message } => {
            let message = peer_message(message);
            (room, PeerWrite::Delete { message }, Vec::new())
        }
        Wire::React {
            room,
            message,
            emoji,
            on,
        } => {
            let message = peer_message(message);
            (room, PeerWrite::React { message, emoji, on }, Vec::new())
        }
        Wire::Seats {
            room,
            first,
            seated,
            risen,
        } => {
            let write = PeerWrite::Seats {
                first,
                seated,
                risen,
            };
            (room, write, Vec::new())
        }
    }
}

impl protocol::Speaks<Messaging> for crate::Chat {
    fn take(
        ctx: &ExecCtx,
        peer: &protocol::Peer,
        op: messaging_protocol::Op,
    ) -> Result<messaging_protocol::Answer, Error> {
        let (room, write, files) = peer_write(op);
        let speaker = match peer.via.as_deref() == Some(<Messaging as Protocol>::ROLE) {
            true => Speaker::TheirChat,
            false => Speaker::OneAccount,
        };
        let sender = Principal::Account(peer.here);
        from_peer(ctx, &sender, speaker, room, write, files)?;
        Ok(messaging_protocol::Answer::Taken)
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
    let (write, sent) = match writing {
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
            let write = match (notice, blocks.first()) {
                (true, Some(Block::Notice(notice))) => PeerWrite::Notify {
                    message_id: message_id.clone(),
                    thread,
                    notice: Notice {
                        concerns: Vec::new(),
                        ..notice.clone()
                    },
                },
                _ => PeerWrite::Post {
                    message_id: message_id.clone(),
                    blocks: sending.blocks(ctx, blocks)?,
                    thread,
                },
            };
            let files = match &write {
                PeerWrite::Post { .. } => files_of(ctx, blocks)?,
                _ => Vec::new(),
            };
            let post = Sent::Post(message_id);
            return sending.send(ctx, write, files, post, local_mentions(blocks));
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
            let edit = PeerWrite::Edit {
                message,
                blocks: sending.blocks(ctx, blocks)?,
                base_rev: *base_rev,
            };
            let files = files_of(ctx, blocks)?;
            return sending.send(ctx, edit, files, sent, about);
        }
        Writing::Deleted => {
            let Some(message) = sending.named(&written.message_id) else {
                return Ok(());
            };
            let deleted = SentWrite::Delete { message_id };
            (PeerWrite::Delete { message }, deleted)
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
            let react = PeerWrite::React {
                message,
                emoji: emoji.clone(),
                on: *on,
            };
            (react, reacted)
        }
    };
    sending.send(ctx, write, Vec::new(), Sent::Write(sent), Vec::new())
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

fn sent_from(ctx: &QueryCtx, sender: &Principal, channel_id: &str) -> Result<LinkId, Error> {
    let afar = match sender {
        Principal::Account(number) => foreign_of(ctx, *number)?,
        Principal::Root => None,
    };
    let Some((link, account)) = afar else {
        return Err(unauthorized(
            "FromPeer is a linked channel's write from another network, which crosspond sends: write here through conversations",
        ));
    };
    if let Some((_, dm_link, theirs)) = crate::foreign_dm_peers(channel_id) {
        return match (dm_link, theirs) == (link, account) {
            true => Ok(link),
            false => Err(unauthorized(format!(
                "{channel_id} is a direct room with account {theirs} over link {dm_link}: only that user writes there from another network"
            ))),
        };
    }
    if let Some(pond) = crate::pond_link(channel_id) {
        return match pond == link {
            true => Ok(link),
            false => Err(unauthorized(format!(
                "{channel_id} is the pond room of link {pond}: only that link writes there from another network"
            ))),
        };
    }
    match PEERS.get(ctx, &channel_id.to_owned())? {
        Some(peer) if peer.link == link => Ok(link),
        Some(_) | None => Err(unauthorized(format!(
            "#{channel_id} is not linked over link {link}: only the link its owner linked it to writes there with FromPeer"
        ))),
    }
}

/// Whose word a write from a linked network is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Speaker {
    /// The program filling the messaging role there: what it says of its network's accounts holds.
    TheirChat,
    /// One account there, which speaks for itself alone.
    OneAccount,
}

pub(crate) fn from_peer(
    ctx: &ExecCtx,
    sender: &Principal,
    speaker: Speaker,
    channel_id: String,
    write: PeerWrite,
    files: Vec<File>,
) -> Result<(), Error> {
    let from = sent_from(ctx, sender, &channel_id)?;
    let kept = crate::discussed::kept(ctx)?;
    if let (Some((account, _, _)), Principal::Account(afar)) =
        (crate::foreign_dm_peers(&channel_id), sender)
    {
        crate::ops::open_from_afar(ctx, &channel_id, account, *afar)?;
    }
    let pond_to_open = crate::pond_link(&channel_id).filter(|_| !CHANNELS.has(ctx, &channel_id));
    if let Some(link) = pond_to_open {
        open_pond(ctx, link)?;
    }
    if let PeerWrite::Seats {
        first,
        seated,
        risen,
    } = write
    {
        if speaker == Speaker::OneAccount {
            return Err(unauthorized(format!(
                "who is seated there crosses only from the program filling {} there, not from one of its accounts",
                <Messaging as Protocol>::ROLE
            )));
        }
        return seats_from(ctx, &channel_id, from, first, seated, risen);
    }
    let id_of = |named: &PeerMessage| match named {
        PeerMessage::Here(id) => id.clone(),
        PeerMessage::There(id) => copy_id(&kept, from, id),
    };
    let write = match write {
        PeerWrite::Post {
            message_id,
            blocks,
            thread,
        } => Carried::Post {
            thread: thread.as_ref().map(id_of),
            message_id: copy_id(&kept, from, &message_id),
            blocks: received(ctx, from, blocks)?,
        },
        PeerWrite::Notify {
            message_id,
            thread,
            notice,
        } => Carried::Notify {
            thread: thread.as_ref().map(id_of),
            message_id: copy_id(&kept, from, &message_id),
            notice,
            text: None,
        },
        PeerWrite::Edit {
            message,
            blocks,
            base_rev,
        } => Carried::Edit {
            message_id: id_of(&message),
            blocks: received(ctx, from, blocks)?,
            base_rev,
        },
        PeerWrite::Delete { message } => Carried::Delete {
            message_id: id_of(&message),
        },
        PeerWrite::React { message, emoji, on } => Carried::React {
            message_id: id_of(&message),
            emoji,
            on,
        },
        PeerWrite::Seats { .. } => return Ok(()),
    };
    crate::arriving::arrive(ctx, &channel_id, from, sender, write, files)
}
