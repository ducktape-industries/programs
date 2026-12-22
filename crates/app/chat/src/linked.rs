//! A channel linked to its peer on another network: what an account of this network writes there
//! is sent to the peer through crosspond, what the peer sends runs here as the account identity
//! issued its author, and a mention crosses the link as an account of one end or the other.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, ProgramId, QueryCtx, Reply as Answer, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use crosspond_contract as role;
use identity_contract::FOREIGN;
use messaging_protocol::{Chunk, File, Messaging, Named};
use protocol::Protocol;

use conversations_contract::foreign::{foreign_profile, issued};
use conversations_contract::message::{Attachment, every_block};
use conversations_contract::{Block, Carried, Event, Mark, Notice, Span, Told};
pub use conversations_contract::{foreign_of, is_foreign};

use crate::state::{CHANNELS, DELIVERED_OVER, DELIVERIES, MEMBERS, PEERS, channel};
use crate::{
    AccountNumber, BlobId, ChannelRow, LinkId, Op, Peer, PeerDelivery, PeerMessage, PeerWrite,
    Principal, rules,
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
    let Some(peer) = peer else {
        PEERS.remove(ctx, &room.id);
        return Ok(());
    };
    PEERS.put(ctx, &room.id, &peer);
    match sender {
        Principal::Account(account) if !is_foreign(*account) => {
            seats_page(ctx, &room.id, *account, None, true)
        }
        _ => Ok(()),
    }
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

fn seats_page(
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
    let last = seated.last().copied().unwrap_or(account);
    let told = seats_told(channel_id, account, last);
    send_seats(ctx, channel_id, account, write, seated, Some(told))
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
    send_seats(ctx, channel_id, *account, write, about, None)
}

fn send_seats(
    ctx: &ExecCtx,
    channel_id: &str,
    account: AccountNumber,
    write: PeerWrite,
    about: Vec<AccountNumber>,
    told: Option<Vec<u8>>,
) -> Result<(), Error> {
    let Some(peer) = PEERS.get(ctx, &channel_id.to_owned())? else {
        return Ok(());
    };
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let sends =
        link_of(ctx, &crosspond, peer.link)?.is_some_and(|row| row.peer.is_some() && !row.closed);
    if !sends {
        return Ok(());
    }
    let sent = ToPeer {
        peer,
        account,
        write,
        files: Vec::new(),
        told,
        about,
    };
    to_peer(ctx, &crosspond, sent)
}

fn seats_told(channel_id: &str, account: AccountNumber, after: AccountNumber) -> Vec<u8> {
    let unknown = role::Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    };
    let whole = abi::encode(&Op::SeatsDelivered {
        channel_id: channel_id.to_owned(),
        account,
        after,
        delivery: unknown.clone(),
    });
    let tail = abi::encode(&unknown).len();
    whole[..whole.len() - tail].to_vec()
}

pub(crate) fn seats_delivered(
    ctx: &ExecCtx,
    channel_id: &str,
    account: AccountNumber,
    after: AccountNumber,
    delivery: role::Delivery,
) -> Result<(), Error> {
    if by_crosspond(ctx).is_none() {
        return Err(unauthorized(
            "only crosspond tells what became of a page of seats",
        ));
    }
    if delivery.result.is_err() {
        return Ok(());
    }
    seats_page(ctx, channel_id, account, Some(after), false)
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
    for theirs in seated {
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

struct Sending {
    crosspond: ProgramId,
    peer: Peer,
    here: String,
    account: AccountNumber,
    kept: String,
}

fn sending(ctx: &ExecCtx, sender: &Principal, channel_id: &str) -> Result<Option<Sending>, Error> {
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
        crosspond,
        peer,
        here: String::from_utf8_lossy(&ctx.env().chain_id).into_owned(),
        account: *account,
        kept: crate::discussed::kept(ctx)?,
    }))
}

impl Sending {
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
        told: Option<Vec<u8>>,
        about: Vec<AccountNumber>,
    ) -> Result<(), Error> {
        let sent = ToPeer {
            peer: self.peer,
            account: self.account,
            write,
            files,
            told,
            about,
        };
        to_peer(ctx, &self.crosspond, sent)
    }
}

struct ToPeer {
    peer: Peer,
    account: AccountNumber,
    write: PeerWrite,
    files: Vec<File>,
    told: Option<Vec<u8>>,
    about: Vec<AccountNumber>,
}

fn to_peer(ctx: &ExecCtx, crosspond: &ProgramId, sent: ToPeer) -> Result<(), Error> {
    let ToPeer {
        peer,
        account,
        write,
        files,
        told,
        about,
    } = sent;
    let heard = protocol::heard::<Messaging>(ctx, peer.link)?;
    let speaks_messaging = protocol::chosen::<Messaging>(&heard).is_some();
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
    let blobs: Vec<(BlobId, u64)> = (files.iter())
        .flat_map(|file| &file.chunks)
        .map(|chunk| (BlobId::Sha256(chunk.sha256), chunk.len))
        .collect();
    if !blobs.is_empty() {
        let offer = role::Op::Offer {
            link: peer.link,
            port: <Messaging as Protocol>::ROLE.to_owned(),
            blobs,
        };
        ctx.emit(crosspond.clone(), &offer, Answer::None);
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
        from_peer(ctx, &Principal::Account(peer.here), room, write, files)?;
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
    let Some(blob) = object.and_then(|object| ctx.blob_get(object)) else {
        return Ok(None);
    };
    let held: files_contract::FileObj =
        abi::decode(&blob.body).map_err(::program::kernel::error_from)?;
    let mut chunks = Vec::new();
    for chunk in held.chunks {
        let BlobId::Sha256(sha256) = chunk else {
            return Ok(None);
        };
        let Some(header) = ctx.blob_stat(chunk) else {
            return Ok(None);
        };
        let len = header.len;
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

pub(crate) fn delivery_told(channel_id: &str, message_id: &str) -> Vec<u8> {
    let unknown = role::Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    };
    let whole = abi::encode(&Op::Delivered {
        channel_id: channel_id.to_owned(),
        message_id: message_id.to_owned(),
        delivery: unknown.clone(),
    });
    let tail = abi::encode(&unknown).len();
    whole[..whole.len() - tail].to_vec()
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
    let owner = holder_of_links(ctx, &crosspond)?;
    let id = crate::pond_channel_id(link);
    let name = format!("pond/{}-{}", row.name, first_eight_hex_digits(&row.network));
    let peer = Peer {
        link,
        channel_id: crate::pond_channel_id(theirs),
    };
    crate::ops::open_pond(ctx, &owner, &id, name)?;
    PEERS.put(ctx, &id, &peer);
    record_handed_to(ctx, &id, &owner)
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
        key: CHANNELS.key(&id.to_owned()),
        to,
    };
    ctx.emit(ownership_role, &transfer, Answer::None);
    Ok(())
}

pub(crate) fn delivered(
    ctx: &ExecCtx,
    channel_id: String,
    message_id: String,
    delivery: role::Delivery,
) -> Result<(), Error> {
    if by_crosspond(ctx).is_none() {
        return Err(unauthorized(
            "only crosspond tells chat what became of a post it sent to a peer",
        ));
    }
    let key = (channel_id, message_id);
    if !DELIVERIES.has(ctx, &key) {
        return Ok(());
    }
    let told = match delivery.result {
        Ok(_) => PeerDelivery::Delivered,
        Err(refusal) => PeerDelivery::Refused(refusal),
    };
    DELIVERIES.put(ctx, &key, &told);
    DELIVERED_OVER.put(ctx, &key, &delivery.to);
    Ok(())
}

pub(crate) fn deliveries(
    ctx: &QueryCtx,
    channel_id: &str,
    message_ids: Vec<String>,
) -> Result<Vec<(String, PeerDelivery)>, Error> {
    let mut told = Vec::new();
    for message_id in message_ids {
        let key = (channel_id.to_owned(), message_id);
        if let Some(delivery) = DELIVERIES.get(ctx, &key)? {
            told.push((key.1, delivery));
        }
    }
    Ok(told)
}

pub(crate) fn delivered_over(
    ctx: &QueryCtx,
    channel_id: &str,
    message_ids: Vec<String>,
) -> Result<Vec<(String, LinkId)>, Error> {
    let mut over = Vec::new();
    for message_id in message_ids {
        let key = (channel_id.to_owned(), message_id);
        if let Some(link) = DELIVERED_OVER.get(ctx, &key)? {
            over.push((key.1, link));
        }
    }
    Ok(over)
}

pub(crate) fn told(ctx: &ExecCtx, room: &ChannelRow, told: &Told) -> Result<(), Error> {
    if !foreign_principal(&told.author) {
        fenced(ctx, told)?;
    }
    let Some(sending) = sending(ctx, &told.author, &room.id)? else {
        return Ok(());
    };
    let write = match &told.event {
        Event::Posted {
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
            let message_id = told.message_id.clone();
            DELIVERIES.put(
                ctx,
                &(room.id.clone(), message_id.clone()),
                &PeerDelivery::Owed,
            );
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
            let owed = delivery_told(&room.id, &message_id);
            return sending.send(ctx, write, files, Some(owed), local_mentions(blocks));
        }
        Event::Edited { blocks, base_rev } => {
            let Some(message) = sending.named(&told.message_id) else {
                return Ok(());
            };
            let about = local_mentions(blocks);
            let edit = PeerWrite::Edit {
                message,
                blocks: sending.blocks(ctx, blocks)?,
                base_rev: *base_rev,
            };
            let files = files_of(ctx, blocks)?;
            return sending.send(ctx, edit, files, None, about);
        }
        Event::Deleted => {
            let Some(message) = sending.named(&told.message_id) else {
                return Ok(());
            };
            PeerWrite::Delete { message }
        }
        Event::Reacted { emoji, on } => {
            let Some(message) = sending.named(&told.message_id) else {
                return Ok(());
            };
            PeerWrite::React {
                message,
                emoji: emoji.clone(),
                on: *on,
            }
        }
    };
    sending.send(ctx, write, Vec::new(), None, Vec::new())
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

fn fenced(ctx: &QueryCtx, told: &Told) -> Result<(), Error> {
    let posted = matches!(told.event, Event::Posted { .. });
    if !posted {
        return Ok(());
    }
    let kept = crate::discussed::kept(ctx)?;
    match copied(&kept, &told.message_id) {
        Some(_) => Err(unauthorized(format!(
            "{} names a message another network sent: only a linked channel's peer writes one",
            told.message_id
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

pub(crate) fn from_peer(
    ctx: &ExecCtx,
    sender: &Principal,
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
