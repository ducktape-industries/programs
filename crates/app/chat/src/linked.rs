//! A channel linked to its peer on another network: what an account of this network writes there
//! is sent to the peer through crosspond, what the peer sends runs here as the account identity
//! issued its author, and a mention crosses the link as an account of one end or the other.
use std::collections::BTreeMap;

use ::program::{
    Error, ExecCtx, Need, ProgramId, QueryCtx, Reply as Answer, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::role::crosspond as role;
use abi::role::identity::{FOREIGN, Kind};

use crate::state::{CHANNELS, DELIVERIES, MESSAGE_IDS, PEERS, channel, message};
use crate::{
    AccountNumber, Block, LinkId, Mark, MsgRow, NetworkId, Notice, Op, Peer, PeerDelivery,
    PeerMessage, PeerWrite, Principal, Span, message_key, rules,
};

pub fn copy_id(link: LinkId, message_id: &str) -> String {
    let id = format!("{link}:{message_id}");
    crate::namespace::id(crate::PROGRAM, &id)
}

pub fn copied(message_id: &str) -> Option<(LinkId, &str)> {
    let (program, rest) = message_id.split_once(':')?;
    if program != crate::PROGRAM {
        return None;
    }
    let (link, id) = rest.split_once(':')?;
    let parsed: LinkId = link.parse().ok()?;
    (parsed.to_string() == link).then_some((parsed, id))
}

pub fn is_foreign(number: AccountNumber) -> bool {
    number & FOREIGN != 0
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

pub(crate) fn home(ctx: &QueryCtx, crosspond: &ProgramId) -> Result<NetworkId, Error> {
    match ask(ctx, crosspond, &role::Query::Home)? {
        role::Reply::Home(network) => Ok(network),
        other => Err(unexpected_reply(crosspond, "Home", &other)),
    }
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

fn only<T: Copy>(held: &[T]) -> Option<T> {
    match held {
        [one] => Some(*one),
        _ => None,
    }
}

pub(crate) fn link_named(ctx: &QueryCtx, name: &str) -> Result<Option<LinkId>, Error> {
    let Some(crosspond) = crosspond(ctx) else {
        return Ok(None);
    };
    let asked = role::Query::Linked {
        name: name.into(),
        after: None,
        limit: Some(2),
    };
    match ask(ctx, &crosspond, &asked)? {
        role::Reply::Linked { links, .. } => Ok(only(&links)),
        other => Err(unexpected_reply(&crosspond, "Linked", &other)),
    }
}

pub(crate) fn account_named(
    ctx: &QueryCtx,
    link: LinkId,
    name: &str,
) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::ForeignNamed {
        link,
        name: name.into(),
        after: None,
        limit: 2,
    };
    match ctx.query::<identity::Query, identity::Reply>(&identity, &asked)? {
        identity::Reply::Numbers { numbers, .. } => Ok(only(&numbers)),
        other => Err(unexpected_reply(&identity, "ForeignNamed", &other)),
    }
}

fn foreign_profile(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<(LinkId, AccountNumber, String)>, Error> {
    if !is_foreign(number) {
        return Ok(None);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::Profile { number };
    match ctx.query::<identity::Query, identity::Reply>(&identity, &asked)? {
        identity::Reply::Profile(Some(profile)) => Ok(match profile.kind {
            Kind::Foreign { link, account } => Some((link, account, profile.name)),
            _ => None,
        }),
        identity::Reply::Profile(None) => Ok(None),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

pub fn foreign_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<(LinkId, AccountNumber)>, Error> {
    Ok(foreign_profile(ctx, number)?.map(|(link, account, _)| (link, account)))
}

pub fn foreign_handle(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<String>, Error> {
    let Some((link, _, name)) = foreign_profile(ctx, number)? else {
        return Ok(None);
    };
    let there = match crosspond(ctx) {
        Some(crosspond) => link_of(ctx, &crosspond, link)?.map(|row| row.name),
        None => None,
    };
    Ok(Some(match there {
        Some(there) => format!("{name}@{there}"),
        None => format!("{name}@link {link}"),
    }))
}

pub(crate) fn issued(
    ctx: &QueryCtx,
    link: LinkId,
    account: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    use abi::role::identity::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::OfForeign { link, account })? {
        Reply::Account(number) => Ok(number),
        other => Err(unexpected_reply(&identity, "OfForeign", &other)),
    }
}

fn mentions(blocks: &[Block]) -> impl Iterator<Item = &Principal> {
    let spans = crate::every_block(blocks).flat_map(Block::spans);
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
        ) if foreign_principal(principal) => confined(ctx, channel_id),
        _ => Ok(()),
    }
}

pub(crate) fn names_foreign_where_linked(
    ctx: &QueryCtx,
    channel_id: &str,
    blocks: &[Block],
) -> Result<(), Error> {
    match mentions(blocks).any(foreign_principal) {
        true => confined(ctx, channel_id),
        false => Ok(()),
    }
}

fn confined(ctx: &QueryCtx, channel_id: &str) -> Result<(), Error> {
    match PEERS.has(ctx, &channel_id.to_owned()) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "#{channel_id} is linked to no other network: a user of another network is named only in a linked channel"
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
        name: format!("{name}@{}", row.name),
    })
}

pub(crate) fn link(ctx: &ExecCtx, channel_id: &str, peer: Option<Peer>) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    rules::not_dm(&room)?;
    if let Some(peer) = &peer {
        rules::id("the peer's channel_id", &peer.channel_id)?;
        let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
        open_link(ctx, &crosspond, peer.link)?;
    }
    crate::ops::touch_channel_for_policy(ctx, &room);
    match peer {
        Some(peer) => PEERS.put(ctx, &room.id, &peer),
        None => PEERS.remove(ctx, &room.id),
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
    }))
}

impl Sending {
    fn named(&self, row: &MsgRow) -> Option<PeerMessage> {
        match copied(&row.message_id) {
            Some((link, id)) if link == self.peer.link => Some(PeerMessage::Here(id.to_owned())),
            Some(_) => None,
            None => Some(PeerMessage::There(row.message_id.clone())),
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
            Some(Principal::Root | Principal::Foreign(_)) | None => span.clone(),
        }))
    }

    fn send(self, ctx: &ExecCtx, write: PeerWrite, told: Option<Vec<u8>>) {
        let op = Op::FromPeer {
            channel_id: self.peer.channel_id,
            write,
        };
        let send = role::Op::SendFor {
            to: self.peer.link,
            port: crate::ROLE.into(),
            op: abi::encode(&op),
            deadline: None,
            account: self.account,
            told,
        };
        ctx.emit(self.crosspond, &send, Answer::None);
    }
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

pub(crate) fn told(channel_id: &str, message_id: &str) -> Vec<u8> {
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

fn by_crosspond(ctx: &QueryCtx) -> Option<ProgramId> {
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
    if CHANNELS.has(ctx, &id) {
        return Ok(());
    }
    opened_pond(ctx, sender, &id, link)?;
    let message_id = crate::namespace::id(&crosspond, &format!("welcome-{link}"));
    crate::ops::post(ctx, sender, id, message_id, greeting, None)
}

fn opened_pond(ctx: &ExecCtx, owner: &Principal, id: &str, link: LinkId) -> Result<(), Error> {
    if CHANNELS.has(ctx, &id.to_owned()) {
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
    let peer = Peer {
        link,
        channel_id: crate::pond_channel_id(theirs),
    };
    crate::ops::open_pond(ctx, owner, id, format!("pond/{}", row.name), peer)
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

pub(crate) fn posted(ctx: &ExecCtx, sender: &Principal, row: &MsgRow) -> Result<(), Error> {
    let Some(sending) = sending(ctx, sender, &row.channel_id)? else {
        return Ok(());
    };
    let thread = match row.thread {
        Some(root) => match sending.named(&message(ctx, &row.channel_id, root)?) {
            Some(root) => Some(root),
            None => return Ok(()),
        },
        None => None,
    };
    let message_id = row.message_id.clone();
    let told = told(&row.channel_id, &message_id);
    DELIVERIES.put(
        ctx,
        &(row.channel_id.clone(), message_id.clone()),
        &PeerDelivery::Owed,
    );
    let write = match row.notice() {
        Some(notice) => PeerWrite::Notify {
            message_id,
            thread,
            notice: Notice {
                concerns: Vec::new(),
                ..notice.clone()
            },
        },
        None => PeerWrite::Post {
            message_id,
            blocks: sending.blocks(ctx, &row.blocks)?,
            thread,
        },
    };
    sending.send(ctx, write, Some(told));
    Ok(())
}

fn about(
    ctx: &ExecCtx,
    sender: &Principal,
    row: &MsgRow,
    write: impl FnOnce(&Sending, PeerMessage) -> Result<PeerWrite, Error>,
) -> Result<(), Error> {
    let Some(sending) = sending(ctx, sender, &row.channel_id)? else {
        return Ok(());
    };
    let Some(message) = sending.named(row) else {
        return Ok(());
    };
    let write = write(&sending, message)?;
    sending.send(ctx, write, None);
    Ok(())
}

pub(crate) fn edited(ctx: &ExecCtx, sender: &Principal, row: &MsgRow) -> Result<(), Error> {
    about(ctx, sender, row, |sending, message| {
        Ok(PeerWrite::Edit {
            message,
            blocks: sending.blocks(ctx, &row.blocks)?,
            base_rev: row.base_rev,
        })
    })
}

pub(crate) fn deleted(ctx: &ExecCtx, sender: &Principal, row: &MsgRow) -> Result<(), Error> {
    about(ctx, sender, row, |_, message| {
        Ok(PeerWrite::Delete { message })
    })
}

pub(crate) fn reacted(
    ctx: &ExecCtx,
    sender: &Principal,
    row: &MsgRow,
    emoji: &str,
    on: bool,
) -> Result<(), Error> {
    about(ctx, sender, row, |_, message| {
        Ok(PeerWrite::React {
            message,
            emoji: emoji.to_owned(),
            on,
        })
    })
}

fn sent_from(ctx: &QueryCtx, sender: &Principal, channel_id: &str) -> Result<LinkId, Error> {
    let afar = match sender {
        Principal::Account(number) => foreign_of(ctx, *number)?,
        Principal::Root | Principal::Foreign(_) => None,
    };
    let Some((link, account)) = afar else {
        return Err(unauthorized(
            "FromPeer is a linked channel's write from another network, which crosspond sends: write here with PostMessage, EditMessage, DeleteMessage or AddReaction",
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

fn seq_of(
    ctx: &QueryCtx,
    from: LinkId,
    channel_id: &str,
    named: &PeerMessage,
) -> Result<Option<u64>, Error> {
    let id = match named {
        PeerMessage::Here(id) => id.clone(),
        PeerMessage::There(id) => copy_id(from, id),
    };
    Ok(match MESSAGE_IDS.get(ctx, &id)? {
        Some((channel, seq)) if channel == channel_id => Some(seq),
        Some(_) | None => None,
    })
}

fn found(
    ctx: &QueryCtx,
    from: LinkId,
    channel_id: &str,
    named: &PeerMessage,
) -> Result<u64, Error> {
    seq_of(ctx, from, channel_id, named)?
        .ok_or_else(|| not_found(format!("{channel_id} holds no message {named:?}")))
}

pub(crate) fn needs(
    ctx: &QueryCtx,
    channel_id: &str,
    write: &PeerWrite,
) -> Result<Vec<Need>, Error> {
    let Some(sender) = &ctx.env().sender else {
        return Ok(Vec::new());
    };
    let from = sent_from(ctx, sender, channel_id)?;
    let (named, deletes) = match write {
        PeerWrite::Edit { message, .. } => (message, false),
        PeerWrite::Delete { message } => (message, true),
        PeerWrite::Post { .. } | PeerWrite::Notify { .. } | PeerWrite::React { .. } => {
            return Ok(Vec::new());
        }
    };
    let Some(seq) = seq_of(ctx, from, channel_id, named)? else {
        return Ok(Vec::new());
    };
    let key = message_key(channel_id, seq);
    Ok(vec![match deletes {
        true => Need::delete(key),
        false => Need::write(key),
    }])
}

pub(crate) fn from_peer(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    write: PeerWrite,
) -> Result<(), Error> {
    let from = sent_from(ctx, sender, &channel_id)?;
    if let (Some((account, _, _)), Principal::Account(afar)) =
        (crate::foreign_dm_peers(&channel_id), sender)
    {
        crate::ops::open_from_afar(ctx, &channel_id, account, *afar)?;
    }
    if let Some(link) = crate::pond_link(&channel_id) {
        opened_pond(ctx, &Principal::Root, &channel_id, link)?;
    }
    let thread_of = |thread: Option<PeerMessage>| {
        (thread.map(|root| found(ctx, from, &channel_id, &root))).transpose()
    };
    match write {
        PeerWrite::Post {
            message_id,
            blocks,
            thread,
        } => {
            rules::id("message_id", &message_id)?;
            rules::no_notice(&blocks)?;
            let thread = thread_of(thread)?;
            let id = copy_id(from, &message_id);
            let blocks = received(ctx, from, blocks)?;
            crate::ops::store(ctx, sender, channel_id, id, blocks, thread)
        }
        PeerWrite::Notify {
            message_id,
            thread,
            notice,
        } => {
            rules::id("message_id", &message_id)?;
            rules::notice(ctx, &notice)?;
            let thread = thread_of(thread)?;
            let id = copy_id(from, &message_id);
            let blocks = vec![Block::Notice(notice)];
            crate::ops::store(ctx, sender, channel_id, id, blocks, thread)
        }
        PeerWrite::Edit {
            message,
            blocks,
            base_rev,
        } => {
            let seq = found(ctx, from, &channel_id, &message)?;
            let blocks = received(ctx, from, blocks)?;
            crate::ops::edit(ctx, sender, &channel_id, seq, blocks, base_rev)
        }
        PeerWrite::Delete { message } => {
            let seq = found(ctx, from, &channel_id, &message)?;
            crate::ops::delete(ctx, sender, &channel_id, seq)
        }
        PeerWrite::React { message, emoji, on } => {
            let seq = found(ctx, from, &channel_id, &message)?;
            crate::ops::react(ctx, sender, &channel_id, seq, &emoji, on)
        }
    }
}
