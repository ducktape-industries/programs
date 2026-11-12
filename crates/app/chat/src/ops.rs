//! One function per [`Op`](crate::Op), each named by [`Chat::execute`](crate::Chat)'s
//! match. Each checks first (`rules`), then writes, so a refused op leaves
//! the store as it found it.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, already_exists, invalid, unauthorized, wrong_state};

use crate::attributed::report;
use crate::listen::note;
use crate::mentions::resolve_typed;
use crate::rules;
use crate::state::PEERS;
use crate::state::{
    ANSWERED, CHANNEL_META, CHANNELS, HEADS, MEMBERS, MESSAGE_IDS, PARTICIPANTS, REACTIONS,
    REPLIES, ROOTS, SEAT_COUNTS, channel, message, newest_first, put_message, rooted, toggle,
};
use crate::{
    AccountNumber, Block, ChannelRow, MemberRow, MsgRow, Notice, PageRequest, Peer, PostPolicy,
    Principal, Reaction, dm_channel_id, foreign_dm_channel_id,
};

pub(crate) fn create_channel(
    ctx: &ExecCtx,
    sender: &Principal,
    id: String,
    name: String,
    post_policy: PostPolicy,
    meta: BTreeMap<String, String>,
) -> Result<(), Error> {
    rules::channel_id(&id, &ctx.env())?;
    rules::name(&name)?;
    crate::room_names::admits(ctx, &id, &name)?;
    if CHANNELS.has(ctx, &id) {
        return Err(already_exists(format!("channel {id} exists")));
    }
    CHANNELS.put(ctx, &id, &room(ctx, sender, &id, name, post_policy));
    if !meta.is_empty() {
        CHANNEL_META.put(ctx, &id, &meta);
    }
    seat(ctx, &id, sender.clone())?;
    crate::live::refresh(ctx, &id)
}

pub(crate) fn create_channel_inviting(
    ctx: &ExecCtx,
    sender: &Principal,
    id: String,
    name: String,
    post_policy: PostPolicy,
    meta: BTreeMap<String, String>,
    invited: Vec<Principal>,
) -> Result<(), Error> {
    create_channel(ctx, sender, id.clone(), name, post_policy, meta)?;
    for principal in invited {
        seat(ctx, &id, principal)?;
    }
    Ok(())
}

fn room(
    ctx: &ExecCtx,
    sender: &Principal,
    id: &str,
    name: String,
    post_policy: PostPolicy,
) -> ChannelRow {
    ChannelRow {
        id: id.to_owned(),
        name,
        created_at: ctx.env().time,
        post_policy,
        owner: sender.clone(),
        archived: false,
    }
}

pub(crate) fn open_dm(
    ctx: &ExecCtx,
    sender: &Principal,
    counterpart: AccountNumber,
    name: String,
) -> Result<(), Error> {
    let me = ctx.sender_account()?;
    if me == counterpart {
        return Err(invalid(
            "a dm needs two accounts: name a different account as the counterpart",
        ));
    }
    let id = dm_channel_id(me, counterpart);
    if CHANNELS.has(ctx, &id) {
        return Ok(());
    }
    ctx.require_account(counterpart)?;
    rules::name(&name)?;
    let channel = room(ctx, sender, &id, name, PostPolicy::MembersOnly);
    CHANNELS.put(ctx, &id, &channel);
    for peer in [me, counterpart] {
        seat(ctx, &id, Principal::Account(peer))?;
    }
    Ok(())
}

pub(crate) fn open_foreign_dm(
    ctx: &ExecCtx,
    sender: &Principal,
    counterpart: AccountNumber,
    name: String,
) -> Result<(), Error> {
    let me = ctx.sender_account()?;
    if let Some((link, theirs)) = crate::linked::foreign_of(ctx, counterpart)?
        && CHANNELS.has(ctx, &foreign_dm_channel_id(me, theirs, link))
    {
        return Ok(());
    }
    rules::name(&name)?;
    let direct = crate::linked::direct_peer(ctx, me, counterpart)?;
    let channel = room(ctx, sender, &direct.id, name, PostPolicy::MembersOnly);
    open_direct(ctx, channel, me, counterpart, direct.peer)
}

pub(crate) fn open_pond(
    ctx: &ExecCtx,
    owner: &Principal,
    id: &str,
    name: String,
    peer: Peer,
) -> Result<(), Error> {
    let channel = room(ctx, owner, id, name, PostPolicy::Open);
    CHANNELS.put(ctx, &channel.id, &channel);
    PEERS.put(ctx, &channel.id, &peer);
    crate::live::refresh(ctx, id)
}

pub(crate) fn open_from_afar(
    ctx: &ExecCtx,
    id: &str,
    account: AccountNumber,
    afar: AccountNumber,
) -> Result<(), Error> {
    if CHANNELS.has(ctx, &id.to_owned()) {
        return Ok(());
    }
    ctx.require_account(account)?;
    let direct = crate::linked::direct_peer(ctx, account, afar)?;
    let owner = Principal::Account(account);
    let channel = room(ctx, &owner, id, direct.name, PostPolicy::MembersOnly);
    open_direct(ctx, channel, account, afar, direct.peer)
}

fn open_direct(
    ctx: &ExecCtx,
    channel: ChannelRow,
    account: AccountNumber,
    afar: AccountNumber,
    peer: Peer,
) -> Result<(), Error> {
    CHANNELS.put(ctx, &channel.id, &channel);
    seat(ctx, &channel.id, Principal::Account(account))?;
    seat(ctx, &channel.id, Principal::Account(afar))?;
    PEERS.put(ctx, &channel.id, &peer);
    Ok(())
}

pub(crate) fn rename(ctx: &ExecCtx, id: &str, name: String) -> Result<(), Error> {
    rules::name(&name)?;
    let mut channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    crate::room_names::admits(ctx, id, &name)?;
    channel.name = name;
    CHANNELS.put(ctx, &channel.id, &channel);
    Ok(())
}

pub(crate) fn set_archived(ctx: &ExecCtx, id: &str, archived: bool) -> Result<(), Error> {
    let mut channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    channel.archived = archived;
    CHANNELS.put(ctx, &channel.id, &channel);
    crate::live::refresh(ctx, id)?;
    match archived {
        true => crate::leases::vacate(ctx, id, None),
        false => Ok(()),
    }
}

pub(crate) fn set_post_policy(
    ctx: &ExecCtx,
    id: &str,
    post_policy: PostPolicy,
) -> Result<(), Error> {
    let mut channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    channel.post_policy = post_policy;
    CHANNELS.put(ctx, &channel.id, &channel);
    crate::live::refresh(ctx, id)?;
    crate::leases::vacate_shut_out(ctx, &channel)
}

pub(crate) fn touch_channel_for_policy(ctx: &ExecCtx, channel: &ChannelRow) {
    CHANNELS.put(ctx, &channel.id, channel);
}

fn touch_message_for_author_policy(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let at = MESSAGE_IDS.get(ctx, &row.message_id)?;
    if let Some(at) = at {
        MESSAGE_IDS.put(ctx, &row.message_id, &at);
    }
    Ok(())
}

pub(crate) fn set_meta(ctx: &ExecCtx, id: &str, key: String, value: String) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    touch_channel_for_policy(ctx, &channel);
    let mut meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    meta.insert(key, value);
    CHANNEL_META.put(ctx, &channel.id, &meta);
    Ok(())
}

pub(crate) fn remove_meta(ctx: &ExecCtx, id: &str, key: &str) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    let mut meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    if meta.remove(key).is_none() {
        return Ok(());
    }
    touch_channel_for_policy(ctx, &channel);
    if meta.is_empty() {
        CHANNEL_META.remove(ctx, &channel.id);
    } else {
        CHANNEL_META.put(ctx, &channel.id, &meta);
    }
    Ok(())
}

pub(crate) fn set_membership(
    ctx: &ExecCtx,
    sender: &Principal,
    id: &str,
    principal: Principal,
    member: bool,
) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    if !rules::seats_by_anyone(&channel, member) {
        touch_channel_for_policy(ctx, &channel);
    }
    match member {
        true => seat_joining(ctx, &channel, principal, sender),
        false => unseat(ctx, &channel, principal),
    }
}

pub(crate) fn join(ctx: &ExecCtx, sender: Principal, id: &str, joined: bool) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    if !joined {
        return unseat(ctx, &channel, sender);
    }
    if !rules::seats_by_anyone(&channel, joined) {
        return Err(unauthorized(format!(
            "{id} is members-only: its owner, or whom the owner lists, seats who joins it"
        )));
    }
    seat_joining(ctx, &channel, sender.clone(), &sender)
}

fn seat_joining(
    ctx: &ExecCtx,
    room: &ChannelRow,
    principal: Principal,
    by: &Principal,
) -> Result<(), Error> {
    let joins = !MEMBERS.has(ctx, &(room.id.clone(), principal.clone()));
    seat(ctx, &room.id, principal.clone())?;
    match joins {
        true => crate::arrivals::line(ctx, room, &principal, by),
        false => Ok(()),
    }
}

pub(crate) fn seat(ctx: &ExecCtx, id: &str, principal: Principal) -> Result<(), Error> {
    let key = (id.to_owned(), principal.clone());
    if MEMBERS.has(ctx, &key) {
        return Ok(());
    }
    crate::sealed::seated(ctx, id, &principal)?;
    let row = MemberRow {
        principal: principal.clone(),
        height: ctx.env().height,
        time: ctx.env().time,
    };
    MEMBERS.put(ctx, &key, &row);
    count_seats(ctx, &key.0, |seats| seats + 1)?;
    crate::live::membership(ctx, id, &principal)
}

fn count_seats(ctx: &ExecCtx, id: &str, change: fn(u64) -> u64) -> Result<(), Error> {
    let id = id.to_owned();
    let seats = match SEAT_COUNTS.get(ctx, &id)? {
        Some(seats) => change(seats),
        None => MEMBERS.scan(ctx, MEMBERS.prefix_of(&id))?.len() as u64,
    };
    SEAT_COUNTS.put(ctx, &id, &seats);
    Ok(())
}

pub(crate) fn unseat(
    ctx: &ExecCtx,
    channel: &ChannelRow,
    principal: Principal,
) -> Result<(), Error> {
    let key = (channel.id.clone(), principal.clone());
    if MEMBERS.has(ctx, &key) {
        MEMBERS.remove(ctx, &key);
        count_seats(ctx, &key.0, |seats| seats - 1)?;
    }
    crate::sealed::unseated(ctx, channel, &principal)?;
    if let Principal::Account(account) = &principal {
        crate::listen::forget(ctx, *account, &channel.id);
    }
    crate::live::membership(ctx, &channel.id, &principal)?;
    let still_posts = rules::writable(ctx, channel, &principal).is_ok();
    match still_posts {
        true => Ok(()),
        false => crate::leases::vacate(ctx, &channel.id, Some(&principal)),
    }
}

fn join_by_posting(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let room = channel(ctx, &row.channel_id)?;
    let is_a_notice = row.notice().is_some();
    let joins = rules::seats_by_anyone(&room, true) && !is_a_notice;
    match joins {
        true => seat(ctx, &row.channel_id, row.author.clone()),
        false => Ok(()),
    }
}

pub(crate) fn lists_for_involved(ctx: &ExecCtx, id: &str) -> Result<bool, Error> {
    let meta = CHANNEL_META.get(ctx, &id.to_owned())?.unwrap_or_default();
    let listed = meta.get(crate::LISTED);
    Ok(listed.is_some_and(|listed| listed == crate::INVOLVED))
}

fn seat_involved(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let involved = lists_for_involved(ctx, &row.channel_id)?;
    let open_to_every_poster = !channel(ctx, &row.channel_id)?.members_only();
    let seats_who_takes_part = involved && open_to_every_poster;
    if !seats_who_takes_part {
        return Ok(());
    }
    let mentioned = crate::attributed::mentioned(&row.blocks).map(Principal::Account);
    for principal in std::iter::once(row.author.clone()).chain(mentioned) {
        let key = (row.channel_id.clone(), principal.clone());
        if !MEMBERS.has(ctx, &key) {
            seat(ctx, &row.channel_id, principal)?;
        }
    }
    Ok(())
}

pub(crate) fn post(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
) -> Result<(), Error> {
    post_placed(ctx, sender, channel_id, message_id, blocks, thread, false)
}

pub(crate) fn post_placed(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_channel: bool,
) -> Result<(), Error> {
    rules::no_notice(&blocks)?;
    let blocks = crate::citations::normalize(&blocks, &[]);
    write_placed(
        ctx, sender, channel_id, message_id, blocks, thread, in_channel,
    )
}

pub(crate) fn notify(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    thread: Option<u64>,
    notice: Notice,
) -> Result<(), Error> {
    let blocks = noticed(ctx, notice, None)?;
    write(ctx, sender, channel_id, message_id, blocks, thread)
}

pub(crate) fn noticed(
    ctx: &ExecCtx,
    notice: Notice,
    text: Option<String>,
) -> Result<Vec<Block>, Error> {
    rules::notice(ctx, &notice)?;
    let said = text.filter(|text| !text.trim().is_empty());
    let body = said.map(|text| crate::parse_message(&text));
    let blocks = std::iter::once(Block::Notice(notice)).chain(body.into_iter().flatten());
    Ok(blocks.collect())
}

pub(crate) fn notify_with(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    thread: Option<u64>,
    blocks: Vec<Block>,
    by: Option<Principal>,
) -> Result<(), Error> {
    match &by {
        Some(Principal::Account(account)) if crate::is_foreign(*account) => {
            return Err(invalid(
                "by names who acted: an account of this network, never a user of another",
            ));
        }
        Some(Principal::Account(account)) => ctx.require_account(*account)?,
        Some(Principal::Root) => {
            return Err(invalid("by names who acted: an account, never root"));
        }
        Some(Principal::Foreign(_)) => {
            return Err(invalid(
                "by names who acted: an account of this network, never a user of another",
            ));
        }
        None => {}
    }
    write(
        ctx,
        sender,
        channel_id.clone(),
        message_id.clone(),
        blocks,
        thread,
    )?;
    let Some(by) = by else {
        return Ok(());
    };
    let Some((_, seq)) = MESSAGE_IDS.get(ctx, &message_id)? else {
        return Err(wrong_state(format!("notice {message_id} was not written")));
    };
    let root = message(ctx, &channel_id, seq)?.thread.unwrap_or(seq);
    let following = (channel_id, root, by);
    if !PARTICIPANTS.has(ctx, &following) {
        PARTICIPANTS.put(ctx, &following, &seq);
    }
    Ok(())
}

pub(crate) fn write(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
) -> Result<(), Error> {
    write_placed(ctx, sender, channel_id, message_id, blocks, thread, false)
}

pub(crate) fn write_placed(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_channel: bool,
) -> Result<(), Error> {
    rules::id("message_id", &message_id)?;
    rules::namespace(&message_id, &ctx.env())?;
    store_placed(
        ctx, sender, channel_id, message_id, blocks, thread, in_channel,
    )
}

pub(crate) fn store(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
) -> Result<(), Error> {
    store_placed(ctx, sender, channel_id, message_id, blocks, thread, false)
}

fn store_placed(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_channel: bool,
) -> Result<(), Error> {
    rules::writable(ctx, &channel(ctx, &channel_id)?, sender)?;
    if MESSAGE_IDS.has(ctx, &message_id) {
        return Err(already_exists(format!(
            "message {message_id} exists: choose a new message id"
        )));
    }
    let thread = rooted(ctx, &channel_id, thread)?;
    let blocks = resolve_typed(ctx, blocks)?;
    crate::linked::names_foreign_where_linked(ctx, &channel_id, &blocks)?;
    let row = place(
        ctx, sender, channel_id, message_id, blocks, thread, in_channel,
    )?;
    note(ctx, &row);
    seat_involved(ctx, &row)?;
    join_by_posting(ctx, &row)?;
    crate::open_asks::posted(ctx, &row)?;
    report(ctx, sender, None, &row)?;
    crate::leases::release(ctx, sender, &row.channel_id, thread)?;
    crate::linked::posted(ctx, sender, &row)
}

pub(crate) fn place(
    ctx: &ExecCtx,
    author: &Principal,
    channel_id: String,
    message_id: String,
    blocks: Vec<Block>,
    thread: Option<u64>,
    in_channel: bool,
) -> Result<MsgRow, Error> {
    let seq = HEADS.get(ctx, &channel_id)?.unwrap_or(0) + 1;
    let row = MsgRow {
        channel_id: channel_id.clone(),
        seq,
        message_id: message_id.clone(),
        height: ctx.env().height,
        time: ctx.env().time,
        blocks,
        thread,
        ..MsgRow::by(author.clone())
    };
    if let Some(root) = thread {
        answer(ctx, &channel_id, root, seq, author)?;
    }
    let in_timeline = thread.is_none() || in_channel;
    if in_timeline {
        ROOTS.insert(ctx, &(channel_id.clone(), newest_first(seq)));
    }
    put_message(ctx, &row)?;
    if let Some(client) = ctx.client() {
        crate::state::CLIENTS.put(ctx, &(channel_id.clone(), seq), &client);
    }
    MESSAGE_IDS.put(ctx, &message_id, &(channel_id.clone(), seq));
    HEADS.put(ctx, &channel_id, &seq);
    Ok(row)
}

fn answer(
    ctx: &ExecCtx,
    channel_id: &str,
    root: u64,
    seq: u64,
    sender: &Principal,
) -> Result<(), Error> {
    let mut row = message(ctx, channel_id, root)?;
    forget_answer(ctx, &row);
    let channel_id = channel_id.to_owned();
    let answered = (channel_id.clone(), row.author.clone(), newest_first(seq));
    ANSWERED.put(ctx, &answered, &root);
    REPLIES.insert(ctx, &(channel_id.clone(), root, seq));
    let taking_part = (channel_id.clone(), root, sender.clone());
    if !PARTICIPANTS.has(ctx, &taking_part) {
        PARTICIPANTS.put(ctx, &taking_part, &seq);
    }
    row.reply_count += 1;
    row.last_reply_seq = Some(seq);
    put_message(ctx, &row)?;
    Ok(())
}

fn forget_answer(ctx: &ExecCtx, root: &MsgRow) {
    if let Some(last) = root.last_reply_seq {
        let key = (
            root.channel_id.clone(),
            root.author.clone(),
            newest_first(last),
        );
        ANSWERED.remove(ctx, &key);
    }
}

pub(crate) fn edit(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &str,
    seq: u64,
    blocks: Vec<Block>,
    base_rev: Option<u32>,
) -> Result<(), Error> {
    rules::writable(ctx, &channel(ctx, channel_id)?, sender)?;
    let old = message(ctx, channel_id, seq)?;
    rules::standing(&old)?;
    rules::not_a_notice(&old)?;
    rules::no_notice(&blocks)?;
    let sources = crate::citations::sources(&old.blocks);
    let blocks = crate::citations::normalize(&blocks, &sources);
    let blocks = resolve_typed(ctx, blocks)?;
    crate::linked::names_foreign_where_linked(ctx, channel_id, &blocks)?;
    let row = MsgRow {
        blocks,
        rev: old.rev + 1,
        edited: true,
        edited_at: Some(ctx.env().time),
        base_rev,
        ..old.clone()
    };
    put_message(ctx, &row)?;
    touch_message_for_author_policy(ctx, &old)?;
    note(ctx, &row);
    seat_involved(ctx, &row)?;
    crate::open_asks::edited(ctx, &old, &row)?;
    report(ctx, sender, Some(&old), &row)?;
    crate::linked::edited(ctx, sender, &row)
}

pub(crate) fn delete(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &str,
    seq: u64,
) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    let old = message(ctx, channel_id, seq)?;
    if old.deleted {
        return Ok(());
    }
    match old.author == *sender {
        true => touch_message_for_author_policy(ctx, &old)?,
        false => touch_channel_for_policy(ctx, &room),
    }
    crate::open_asks::deleted(ctx, &old)?;
    let reacted = REACTIONS.scan(ctx, REACTIONS.prefix_of(&(channel_id.to_owned(), seq)))?;
    let mut withdrawn = Vec::new();
    for key in reacted {
        let (_, _, emoji, reactor) = &key;
        withdrawn.extend(crate::attributed::reaction(
            ctx, reactor, &old, emoji, false,
        )?);
        REACTIONS.remove(ctx, &key);
    }
    crate::attributed::reacted(ctx, withdrawn);
    let tombstone = MsgRow {
        blocks: Vec::new(),
        reactions: Vec::new(),
        deleted: true,
        ..old.clone()
    };
    crate::state::SEALED_BODIES.remove(ctx, &(channel_id.to_owned(), seq));
    put_message(ctx, &tombstone)?;
    if let Some(root) = old.thread {
        let mut root = message(ctx, channel_id, root)?;
        root.reply_count = root.reply_count.saturating_sub(1);
        put_message(ctx, &root)?;
    }
    report(ctx, sender, Some(&old), &tombstone)?;
    crate::linked::deleted(ctx, sender, &old)
}

pub(crate) fn count_replies(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("limit is how many replies a run reads: at least 1"));
    }
    let page = REPLIES.batch(ctx, after.as_deref(), limit)?;
    let mut roots: Vec<(String, u64)> = (page.rows.into_iter())
        .map(|((channel_id, root, _), ())| (channel_id, root))
        .collect();
    roots.dedup();
    for (channel_id, root) in roots {
        let thread = REPLIES.range_of(ctx, &(channel_id.clone(), root), &PageRequest::every())?;
        let at = (thread.items.into_iter()).map(|(channel, _, seq)| (channel, seq));
        let live = crate::state::messages(ctx, at)?
            .iter()
            .filter(|row| !row.deleted)
            .count() as u64;
        let mut row = message(ctx, &channel_id, root)?;
        if row.reply_count != live {
            row.reply_count = live;
            put_message(ctx, &row)?;
        }
    }
    ctx.set_return_data(abi::encode(&page.next));
    let Some(next) = page.next else {
        return Ok(());
    };
    let again = crate::Op::CountReplies {
        after: Some(next),
        limit,
    };
    ownership::again_next_block(ctx, &again)
}

pub(crate) fn react(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &str,
    seq: u64,
    emoji: &str,
    on: bool,
) -> Result<(), Error> {
    rules::emoji(emoji)?;
    rules::writable(ctx, &channel(ctx, channel_id)?, sender)?;
    let mut row = message(ctx, channel_id, seq)?;
    if row.deleted {
        return Err(wrong_state("the message is deleted"));
    }
    let key = (channel_id.to_owned(), seq, emoji.to_owned(), sender.clone());
    if REACTIONS.has(ctx, &key) == on {
        return Ok(());
    }
    if on {
        count_in(&mut row.reactions, emoji);
    } else {
        count_out(&mut row.reactions, emoji);
    }
    toggle(ctx, &REACTIONS, &key, on);
    put_message(ctx, &row)?;
    let told = crate::attributed::reaction(ctx, sender, &row, emoji, on)?;
    crate::attributed::reacted(ctx, told.into_iter().collect());
    crate::linked::reacted(ctx, sender, &row, emoji, on)
}

pub(crate) fn refold(
    ctx: &ExecCtx,
    reactor: &Principal,
    channel_id: &str,
    seq: u64,
    from: &str,
    to: &str,
) -> Result<Vec<attribution::Update>, Error> {
    let mut row = message(ctx, channel_id, seq)?;
    let mut told = Vec::new();
    told.extend(crate::attributed::reaction(
        ctx, reactor, &row, from, false,
    )?);
    let held = (channel_id.to_owned(), seq, from.to_owned(), reactor.clone());
    REACTIONS.remove(ctx, &held);
    count_out(&mut row.reactions, from);
    let folded = (channel_id.to_owned(), seq, to.to_owned(), reactor.clone());
    if !REACTIONS.has(ctx, &folded) {
        REACTIONS.insert(ctx, &folded);
        count_in(&mut row.reactions, to);
        told.extend(crate::attributed::reaction(ctx, reactor, &row, to, true)?);
    }
    put_message(ctx, &row)?;
    Ok(told)
}

fn count_in(reactions: &mut Vec<Reaction>, emoji: &str) {
    if let Some(reaction) = reactions.iter_mut().find(|r| r.emoji == emoji) {
        reaction.count += 1;
        return;
    }
    reactions.push(Reaction {
        emoji: emoji.to_owned(),
        count: 1,
        reacted_by_me: false,
    });
    reactions.sort_by(|a, b| a.emoji.cmp(&b.emoji));
}

fn count_out(reactions: &mut Vec<Reaction>, emoji: &str) {
    if let Some(at) = reactions.iter().position(|r| r.emoji == emoji) {
        reactions[at].count -= 1;
        if reactions[at].count == 0 {
            reactions.remove(at);
        }
    }
}

// ── drafts ──────────────────────────────────────────────────────────────────

// `sender` answering in a room before it posts: `text` joins its draft there as one more piece
// (`anew`: in place of the pieces so far), `doing` replaces what it says it is doing, and the
// draft answers under `thread`'s root or at the room's foot; one under another place starts over
