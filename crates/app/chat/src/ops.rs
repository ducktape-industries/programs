//! One function per room [`Op`](crate::Op), each named by [`Chat::execute`](crate::Chat)'s match.
//! Each checks first (`rules`), then writes, so a refused op leaves the store as it found it; a
//! change to who reads or posts in a room is told to conversations.
use identity_role::{CallsAccount as _, Moderation as _, RequireAccount as _, name_and_number};
use ownership_role::{Party, accounts_of, network_owners};
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, abi, already_exists, invalid, not_found, unauthorized};

use crate::opened::keep;
use crate::rules;
use crate::state::{CHANNEL_META, CHANNELS, ChannelId, MEMBERS, PEERS, SEAT_COUNTS, channel};
use crate::{
    AccountNumber, ChannelRow, MemberRow, OpenedRoom, Peer, PostPolicy, Principal, dm_channel_id,
    foreign_dm_channel_id,
};

pub(crate) fn create_channel(
    ctx: &ExecCtx,
    sender: &Principal,
    id: String,
    name: String,
    post_policy: PostPolicy,
    meta: BTreeMap<String, String>,
) -> Result<(), Error> {
    rules::channel_id(&id, ctx)?;
    rules::name(&name)?;
    if CHANNELS.has(ctx, &id) {
        return Err(already_exists(format!(
            "channel {id} exists: Channel says whose it is and what it is for, so talk there if that is the room meant, or open this one under another id"
        )));
    }
    open_room(ctx, sender, &id, name, post_policy, meta)?;
    seat(ctx, &id, sender.clone())?;
    crate::workspace::made(ctx, &id, sender.account())
}

fn open_room(
    ctx: &ExecCtx,
    owner: &Principal,
    id: &str,
    name: String,
    post_policy: PostPolicy,
    meta: BTreeMap<String, String>,
) -> Result<(), Error> {
    let id = id.to_owned();
    keep(ctx, &room(ctx, owner, &id, name, post_policy))?;
    if !meta.is_empty() {
        CHANNEL_META.put(ctx, &id, &meta);
    }
    Ok(())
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
    for principal in &invited {
        somebody(ctx, principal)?;
    }
    create_channel(ctx, sender, id.clone(), name, post_policy, meta)?;
    let mut seated = vec![sender.clone()];
    for principal in invited {
        if !seated.contains(&principal) {
            seated.push(principal.clone());
        }
        seat(ctx, &id, principal)?;
    }
    answer_opened(ctx, id, &seated)
}

fn answer_opened(ctx: &ExecCtx, channel_id: String, seated: &[Principal]) -> Result<(), Error> {
    let opened = OpenedRoom {
        channel_id,
        seated: (seated.iter())
            .map(|principal| named(ctx, principal))
            .collect::<Result<_, _>>()?,
    };
    ctx.set_return_data(abi::encode(&opened));
    Ok(())
}

fn named(ctx: &QueryCtx, principal: &Principal) -> Result<String, Error> {
    match principal {
        Principal::Account(number) => Ok(name_and_number(&ctx.called(*number)?, *number)),
        Principal::Root => Ok("the network itself".to_owned()),
    }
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
    if crate::is_foreign(counterpart) {
        return open_foreign_dm(ctx, sender, counterpart, name);
    }
    let id = dm_channel_id(me, counterpart);
    let both = [me, counterpart].map(Principal::Account);
    if CHANNELS.has(ctx, &id) {
        crate::keyed::keyed(ctx, &id, (me, counterpart))?;
        return answer_opened(ctx, id, &both);
    }
    ctx.require_account(counterpart)?;
    reaches(ctx, me, counterpart)?;
    rules::name(&name)?;
    let channel = room(ctx, sender, &id, name, PostPolicy::MembersOnly);
    keep(ctx, &channel)?;
    for peer in [me, counterpart] {
        seat(ctx, &id, Principal::Account(peer))?;
    }
    crate::keyed::keyed(ctx, &id, (me, counterpart))?;
    crate::workspace::made(ctx, &id, sender.account())?;
    answer_opened(ctx, id, &both)
}

pub(crate) fn reaches(ctx: &ExecCtx, from: AccountNumber, to: AccountNumber) -> Result<(), Error> {
    match ctx.those_who_block(from, [to])?.is_empty() {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "account {to} blocks account {from}: no direct room opens from it"
        ))),
    }
}

pub(crate) fn open_foreign_dm(
    ctx: &ExecCtx,
    sender: &Principal,
    counterpart: AccountNumber,
    name: String,
) -> Result<(), Error> {
    let me = ctx.sender_account()?;
    let both = [me, counterpart].map(Principal::Account);
    if let Some((link, theirs)) = crate::linked::foreign_of(ctx, counterpart)? {
        let id = foreign_dm_channel_id(me, theirs, link);
        if CHANNELS.has(ctx, &id) {
            return answer_opened(ctx, id, &both);
        }
    }
    rules::name(&name)?;
    let direct = crate::linked::direct_peer(ctx, me, counterpart)?;
    let channel = room(ctx, sender, &direct.id, name, PostPolicy::MembersOnly);
    open_direct(ctx, channel, me, counterpart, direct.peer)?;
    answer_opened(ctx, direct.id, &both)
}

pub(crate) fn open_pond(
    ctx: &ExecCtx,
    owner: &Principal,
    id: &str,
    name: String,
) -> Result<(), Error> {
    let whose = match owner {
        Principal::Account(account) => BTreeSet::from([*account]),
        Principal::Root => the_networks_owners(ctx)?,
    };
    match CHANNELS.get(ctx, &id.to_owned())? {
        Some(open) => {
            let reshaped = ChannelRow {
                name,
                owner: owner.clone(),
                post_policy: PostPolicy::Open,
                ..open
            };
            keep(ctx, &reshaped)?;
            crate::discussed::retell(ctx, id);
        }
        None => {
            open_room(ctx, owner, id, name, PostPolicy::Open, BTreeMap::new())?;
            crate::workspace::made(ctx, id, whose.first().copied())?;
        }
    }
    for account in whose {
        seat(ctx, id, Principal::Account(account))?;
    }
    Ok(())
}

/// Where the validators' vote holds the links, nobody would come upon the room: they are seated in it, and
/// it goes where what the first of them makes goes.
fn the_networks_owners(ctx: &QueryCtx) -> Result<BTreeSet<AccountNumber>, Error> {
    match network_owners(ctx)? {
        Some(group) => accounts_of(ctx, &Party::Group(group)),
        None => Ok(BTreeSet::new()),
    }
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
    reaches(ctx, afar, account)?;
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
    keep(ctx, &channel)?;
    seat(ctx, &channel.id, Principal::Account(account))?;
    seat(ctx, &channel.id, Principal::Account(afar))?;
    PEERS.put(ctx, &channel.id, &peer);
    crate::workspace::made(ctx, &channel.id, channel.owner.account())
}

pub(crate) fn rename(ctx: &ExecCtx, id: &str, name: String) -> Result<(), Error> {
    rules::name(&name)?;
    let mut channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    channel.name = name;
    keep(ctx, &channel)?;
    Ok(())
}

pub(crate) fn set_archived(ctx: &ExecCtx, id: &str, archived: bool) -> Result<(), Error> {
    let was = channel(ctx, id)?;
    rules::not_dm(&was)?;
    crate::networks::LEFT.remove(ctx, &was.id);
    let now = ChannelRow {
        archived,
        ..was.clone()
    };
    crate::opened::rewrite(ctx, Some(&was), &now)?;
    crate::discussed::retell(ctx, id);
    crate::workspace::tell_again(ctx, id)
}

pub(crate) fn set_post_policy(
    ctx: &ExecCtx,
    id: &str,
    post_policy: PostPolicy,
) -> Result<(), Error> {
    let mut channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    let was_open = !channel.members_only();
    channel.post_policy = post_policy;
    keep(ctx, &channel)?;
    crate::discussed::retell(ctx, id);
    match was_open && channel.members_only() {
        true => follow_for_each_seat(ctx, id),
        false => Ok(()),
    }
}

fn follow_for_each_seat(ctx: &ExecCtx, id: &str) -> Result<(), Error> {
    for ((_, seated), _) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&id.to_owned()))? {
        crate::discussed::follow(ctx, id, &seated, true);
    }
    Ok(())
}

pub(crate) fn touch_channel_for_policy(ctx: &ExecCtx, channel: &ChannelRow) -> Result<(), Error> {
    crate::whose::write(ctx, channel)
}

pub(crate) fn set_meta(ctx: &ExecCtx, id: &str, key: String, value: String) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    touch_channel_for_policy(ctx, &channel)?;
    let mut meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    meta.insert(key, value);
    CHANNEL_META.put(ctx, &channel.id, &meta);
    Ok(())
}

pub(crate) fn set_meta_over(
    ctx: &ExecCtx,
    id: &str,
    key: String,
    value: Option<String>,
    over: Option<String>,
) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    let meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    let [began, written] = [&over, &value].map(|text| text.as_deref().unwrap_or_default());
    let stands = meta.get(&key).map(String::as_str).unwrap_or_default();
    let text = both_edits::both(began, stands, written);
    if text == stands {
        touch_channel_for_policy(ctx, &channel)?;
        return Ok(());
    }
    match text.trim().is_empty() {
        true => remove_meta(ctx, id, &key),
        false => set_meta(ctx, id, key, text),
    }
}

pub(crate) fn remove_meta(ctx: &ExecCtx, id: &str, key: &str) -> Result<(), Error> {
    let channel = channel(ctx, id)?;
    rules::not_dm(&channel)?;
    let mut meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    if meta.remove(key).is_none() {
        return Ok(());
    }
    touch_channel_for_policy(ctx, &channel)?;
    if meta.is_empty() {
        CHANNEL_META.remove(ctx, &channel.id);
    } else {
        CHANNEL_META.put(ctx, &channel.id, &meta);
    }
    Ok(())
}

/// Whoever is seated by another is named by them, and a number may be a guess: a seat is for an
/// account there is.
fn somebody(ctx: &ExecCtx, principal: &Principal) -> Result<(), Error> {
    match principal {
        Principal::Account(number) => ctx.require_account(*number),
        Principal::Root => Ok(()),
    }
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
        touch_channel_for_policy(ctx, &channel)?;
    }
    match member {
        true => {
            somebody(ctx, &principal)?;
            seat_joining(ctx, &channel, principal, sender)
        }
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
        let next = ask_its_owner(ctx, id, "a SetMembership of your account there")?;
        return Err(unauthorized(format!(
            "{id} is members-only: its owner, or whom the owner lists, seats who joins it. {next}"
        )));
    }
    seat_joining(ctx, &channel, sender.clone(), &sender)
}

fn ask_its_owner(ctx: &ExecCtx, id: &str, what: &str) -> Result<String, Error> {
    match ownership_role::recorded_owner(ctx, crate::owned_key(id))? {
        Some(owner) => ownership_role::asked_to_sign(ctx, &owner, what),
        None => Ok(ctx.env().ask_to_sign("its owner", what)),
    }
}

pub(crate) fn seat_joining(
    ctx: &ExecCtx,
    room: &ChannelRow,
    principal: Principal,
    by: &Principal,
) -> Result<(), Error> {
    let joins = !MEMBERS.has(ctx, &(room.id.clone(), principal.clone()));
    seat(ctx, &room.id, principal.clone())?;
    if !joins {
        return Ok(());
    }
    crate::linked::seat_changed(ctx, &room.id, &principal, true)?;
    crate::arrivals::line(ctx, room, &principal, by)
}

pub(crate) fn seat(ctx: &ExecCtx, id: &str, principal: Principal) -> Result<(), Error> {
    let key = (id.to_owned(), principal.clone());
    if MEMBERS.has(ctx, &key) {
        return Ok(());
    }
    let row = MemberRow {
        principal: principal.clone(),
        height: ctx.env().height,
        time: ctx.env().time,
    };
    MEMBERS.put(ctx, &key, &row);
    crate::shown::seated(ctx, id, &principal);
    crate::people::seated(ctx, id, &principal)?;
    count_seats(ctx, &key.0, |seats| seats + 1)?;
    crate::discussed::follow(ctx, id, &principal, true);
    Ok(())
}

fn count_seats(ctx: &ExecCtx, id: &str, change: fn(u64) -> u64) -> Result<(), Error> {
    let id = id.to_owned();
    let seats = match SEAT_COUNTS.get(ctx, &id)? {
        Some(seats) => change(seats),
        None => count(ctx, &id)?,
    };
    SEAT_COUNTS.put(ctx, &id, &seats);
    Ok(())
}

fn count(ctx: &QueryCtx, id: &ChannelId) -> Result<u64, Error> {
    Ok(MEMBERS.scan(ctx, MEMBERS.prefix_of(id))?.len() as u64)
}

/// How many sit in a room, counted from its seats where none was given or taken since counts are kept.
pub(crate) fn seat_count(ctx: &QueryCtx, id: &ChannelId) -> Result<u64, Error> {
    match SEAT_COUNTS.get(ctx, id)? {
        Some(seats) => Ok(seats),
        None => count(ctx, id),
    }
}

pub(crate) fn unseat(
    ctx: &ExecCtx,
    channel: &ChannelRow,
    principal: Principal,
) -> Result<(), Error> {
    let key = (channel.id.clone(), principal.clone());
    if MEMBERS.has(ctx, &key) {
        MEMBERS.remove(ctx, &key);
        crate::shown::unseated(ctx, &channel.id, &principal);
        crate::people::unseated(ctx, &channel.id, &principal);
        count_seats(ctx, &key.0, |seats| seats - 1)?;
        crate::linked::seat_changed(ctx, &channel.id, &principal, false)?;
    }
    crate::discussed::follow(ctx, &channel.id, &principal, false);
    Ok(())
}

pub(crate) fn lists_for_involved(ctx: &ExecCtx, id: &str) -> Result<bool, Error> {
    let meta = CHANNEL_META.get(ctx, &id.to_owned())?.unwrap_or_default();
    let listed = meta.get(crate::LISTED);
    Ok(listed.is_some_and(|listed| listed == crate::INVOLVED))
}

pub(crate) fn moderate(ctx: &ExecCtx, channel_id: &str, seq: u64) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    touch_channel_for_policy(ctx, &room)?;
    let peers_alone_read_it = crate::is_direct(&room.id);
    let reader = (room.owner.account()).filter(|_| peers_alone_read_it);
    let at = crate::discussed::resource(&room.id);
    let Some(message) = messaging_trait::at(ctx, at, seq, reader)? else {
        return Err(not_found(format!("#{} has no message {seq}", room.id)));
    };
    messaging_trait::delete(ctx, message.message_id);
    Ok(())
}
