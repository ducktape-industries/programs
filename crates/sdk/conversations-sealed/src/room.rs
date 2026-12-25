//! A sealed place as its people use it: its group read on in seq order through every start it had,
//! posts sealed and opened, each change of its readers committed, and the place started again.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use conversations_contract::{
    Address, Block, Group, MlsRow, Op, Principal, SealedPost, generation_of, place_at,
};
use error::Error;
use futures::future::try_join_all;
use mls_keys::{Committed, Ending, Heard, Keys, Store};
use mls_view::{Device, Plan, fault};

use crate::archive::{self, History};
use crate::{Client, Held, PAGE, RoomPlan, Sent, emulation, named_generation, room_plan, unbound};

pub struct Words {
    pub unopened: &'static str,
    pub waits: &'static str,
    pub not_live: &'static str,
    pub not_landed: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Readers {
    pub accounts: Option<Vec<u64>>,
    pub archived: bool,
}

pub struct Post {
    pub at: Address,
    pub message_id: String,
    pub blocks: Vec<Block>,
    pub in_timeline: bool,
}

pub enum Opened {
    Blocks(Vec<Block>),
    Later,
    Unopenable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub joined: bool,
    pub owed: bool,
    pub may_commit: bool,
    pub lost: bool,
    pub within: bool,
}

#[derive(Default)]
pub(crate) struct Commits(RefCell<BTreeMap<String, Rc<futures::lock::Mutex<()>>>>);

impl Commits {
    fn turn(&self, place: &str) -> Rc<futures::lock::Mutex<()>> {
        let mut turns = self.0.borrow_mut();
        turns.entry(place.to_owned()).or_default().clone()
    }
}

fn wrong_state(said: &str) -> Error {
    Error::new("wrong_state", said)
}

fn waiting<C: Client>() -> Error {
    wrong_state(C::WORDS.waits)
}

fn post_key(place: &str, seq: u64) -> String {
    format!("mls/post/{place}/{seq}")
}

fn sent_key(place: &str, message_id: &str) -> String {
    format!("mls/sent/{place}/{message_id}")
}

fn entered_mark(place: &str) -> String {
    format!("generation/{place}")
}

pub fn named(place: &str, group: &Group) -> String {
    place_at(place, generation_of(&group.group_id))
}

pub async fn group<C: Client>(host: &C::Host, place: &str) -> Result<Option<Group>, Error> {
    let resource = C::resource(place);
    host.query(conversations_contract::ask::Group { resource })
        .await
}

async fn group_now<C: Client>(host: &C::Host, place: &str) -> Result<Group, Error> {
    let group = group::<C>(host, place).await?;
    group.ok_or_else(|| fault("the room has no group"))
}

async fn keep_blocks<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    label: &str,
    blocks: &[Block],
) -> Result<(), Error> {
    let plain = borsh::to_vec(blocks).map_err(fault)?;
    let sealed = held.keys(host).seal(label.to_owned(), plain).await?;
    host.keep(label, sealed).await
}

async fn kept_blocks<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    label: &str,
) -> Result<Option<Vec<Block>>, Error> {
    let Some(kept) = host.kept(label).await? else {
        return Ok(None);
    };
    let plain = held.keys(host).open(label.to_owned(), kept).await?;
    Ok(plain.and_then(|plain| borsh::from_slice(&plain).ok()))
}

pub async fn read_on<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let read = read_in_turn::<C>(host, held, place, group).await;
    turn.end().await?;
    read
}

async fn read_in_turn<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let current = generation_of(&group.group_id);
    let now = place_at(place, current);
    let joined = mls_view::join(host, held, &now, group).await?;
    archive::keep::<C>(host, held, &now).await?;
    let mut ended = BTreeMap::new();
    loop {
        let asked = conversations_contract::ask::MlsSealed {
            resource: C::resource(place),
            after: keys.cursor(place.to_owned()).await?,
            limit: PAGE,
        };
        let rows = host.query(asked).await?;
        let more = rows.len() >= PAGE as usize;
        for row in &rows {
            let of = named_generation(row);
            if of > current {
                return Ok(false);
            }
            let named = place_at(place, of);
            let entered = match of == current {
                true => joined,
                false => match ended.get(&of) {
                    Some(entered) => *entered,
                    None => {
                        let entered = enter_ended::<C>(host, held, &named).await?;
                        ended.insert(of, entered);
                        entered
                    }
                },
            };
            let reached = entered && reach::<C>(host, held, &named, row.epoch).await?;
            if of == current && !reached {
                return Ok(false);
            }
            if keys.epoch(named.clone()).await? == Some(row.epoch) {
                hear_post::<C>(host, held, place, &named, row).await?;
            }
            keys.read_to(place.to_owned(), row.seq).await?;
        }
        if !more {
            break;
        }
    }
    if !joined {
        return Ok(false);
    }
    forget_ended::<C>(host, held, place, current).await?;
    let reached = reach::<C>(host, held, &now, group.epoch).await?;
    let reads = reached && keys.epoch(now.clone()).await? == Some(group.epoch);
    if reads {
        lend::<C>(host, held, now, group.epoch).await;
    }
    Ok(reads)
}

async fn lend<C: Client>(host: &C::Host, held: &Held<C>, named: String, epoch: u64) {
    let lent = held.local.lent.borrow().get(&named).copied();
    if lent == Some(epoch) {
        return;
    }
    let settled = match held.keys(host).lend(named.clone()).await {
        Ok(()) => true,
        Err(refused) => refused.code == mls_keys::UNKNOWN,
    };
    if settled {
        held.local.lent.borrow_mut().insert(named, epoch);
    }
}

async fn enter_ended<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
) -> Result<bool, Error> {
    let asked = <crate::Sealed<C> as mls_view::Program>::group(host, named).await?;
    match asked {
        Some(group) => mls_view::join(host, held, named, &group).await,
        None => Ok(false),
    }
}

async fn reach<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    epoch: u64,
) -> Result<bool, Error> {
    match held.keys(host).epoch(named.to_owned()).await? {
        Some(mine) if mine < epoch => mls_view::apply(host, held, named, mine, epoch).await,
        Some(_) => Ok(true),
        None => Ok(false),
    }
}

async fn forget_ended<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    current: u64,
) -> Result<(), Error> {
    let keys = held.keys(host);
    let mark = entered_mark(place);
    let before = keys.cursor(mark.clone()).await?;
    if before >= current {
        return Ok(());
    }
    for ended in before..current {
        keys.forget(place_at(place, ended)).await?;
    }
    keys.read_to(mark, current).await
}

async fn hear_post<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    named: &str,
    row: &MlsRow,
) -> Result<(), Error> {
    let label = post_key(place, row.seq);
    let sent = sent_key(place, &row.message_id);
    let own = match row.author == Principal::Account(held.account) {
        true => kept_blocks::<C>(host, held, &sent).await?,
        false => None,
    };
    if let Some(blocks) = own {
        keep_blocks::<C>(host, held, &label, &blocks).await?;
        return host.remove(&sent).await;
    }
    let heard = (held.keys(host))
        .hear(named.to_owned(), row.message.clone())
        .await;
    let blocks = match heard {
        Ok(Heard::Said { plain, sender }) => said_blocks::<C>(held, row, &plain, &sender),
        _ => None,
    };
    let blocks = blocks.unwrap_or_else(|| vec![Block::paragraph(C::WORDS.unopened)]);
    keep_blocks::<C>(host, held, &label, &blocks).await
}

fn said_blocks<C: Client>(
    held: &Held<C>,
    row: &MlsRow,
    plain: &[u8],
    sender: &[u8],
) -> Option<Vec<Block>> {
    let Principal::Account(author) = &row.author else {
        return None;
    };
    SealedPost::opened(plain, sender, &held.chain, *author, &row.message_id)
}

pub async fn kept_posts<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    seqs: &[u64],
) -> Result<BTreeMap<u64, Vec<Block>>, Error> {
    let unopened = [Block::paragraph(C::WORDS.unopened)];
    let read = seqs.iter().map(|&seq| async move {
        let kept = kept_blocks::<C>(host, held, &post_key(place, seq)).await?;
        Ok::<_, Error>(kept.map(|blocks| (seq, blocks)))
    });
    let kept = try_join_all(read).await?.into_iter().flatten();
    Ok(kept.filter(|(_, blocks)| *blocks != unopened).collect())
}

/// The posts at `seqs`, each by itself: what this device kept opens whatever becomes of the rest,
/// and a post that does not open closes no other.
pub async fn open_posts<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    seqs: &[u64],
) -> Result<BTreeMap<u64, Opened>, Error> {
    let kept = kept_posts::<C>(host, held, place, seqs).await?;
    let unread: Vec<u64> = (seqs.iter().copied())
        .filter(|seq| !kept.contains_key(seq))
        .collect();
    let read = open_unread::<C>(host, held, place, &unread).await;
    let read = read.unwrap_or_else(|fault| {
        host.log(&format!(
            "sealed messages: {place} is not read past what is kept: {fault:?}"
        ));
        let closed = unread.iter().map(|&seq| (seq, Opened::Unopenable));
        closed.collect()
    });
    let kept = kept
        .into_iter()
        .map(|(seq, blocks)| (seq, Opened::Blocks(blocks)));
    Ok(kept.chain(read).collect())
}

async fn open_unread<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    unread: &[u64],
) -> Result<BTreeMap<u64, Opened>, Error> {
    let keys = held.keys(host);
    let mut read_to = keys.cursor(place.to_owned()).await?;
    let ahead: Vec<u64> = (unread.iter().copied())
        .filter(|seq| *seq > read_to)
        .collect();
    let group = match ahead.is_empty() {
        true => None,
        false => group::<C>(host, place).await?,
    };
    let mut opened = BTreeMap::new();
    if let Some(group) = group {
        read_on::<C>(host, held, place, &group).await?;
        opened = kept_posts::<C>(host, held, place, &ahead).await?;
        read_to = keys.cursor(place.to_owned()).await?;
    }
    let passed: Vec<u64> = (unread.iter().copied())
        .filter(|seq| *seq <= read_to && !opened.contains_key(seq))
        .collect();
    opened.extend(recover::<C>(host, held, place, &passed).await?);
    let as_opened = |&seq: &u64| {
        let closed = match seq <= read_to {
            true => Opened::Unopenable,
            false => Opened::Later,
        };
        (seq, opened.remove(&seq).map_or(closed, Opened::Blocks))
    };
    Ok(unread.iter().map(as_opened).collect())
}

async fn recover<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    lost: &[u64],
) -> Result<BTreeMap<u64, Vec<Block>>, Error> {
    let mut recovered = BTreeMap::new();
    let (Some(&first), Some(&last)) = (lost.iter().min(), lost.iter().max()) else {
        return Ok(recovered);
    };
    let asked = conversations_contract::ask::MlsSealed {
        resource: C::resource(place),
        after: first.saturating_sub(1),
        limit: u32::try_from(last - first + 1).unwrap_or(u32::MAX),
    };
    let rows = host.query(asked).await?;
    let mut history = History::default();
    for row in rows.iter().filter(|row| lost.contains(&row.seq)) {
        match recover_one::<C>(host, held, place, &mut history, row).await {
            Ok(Some(blocks)) => {
                recovered.insert(row.seq, blocks);
            }
            Ok(None) => {}
            Err(fault) => host.log(&format!(
                "sealed messages: {} of {place} is not opened: {fault:?}",
                row.seq
            )),
        }
    }
    Ok(recovered)
}

async fn recover_one<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    history: &mut History,
    row: &MlsRow,
) -> Result<Option<Vec<Block>>, Error> {
    let opened = history.open::<C>(host, held, place, row).await?;
    let blocks = opened.and_then(|(plain, sender)| said_blocks::<C>(held, row, &plain, &sender));
    if let Some(blocks) = &blocks {
        keep_blocks::<C>(host, held, &post_key(place, row.seq), blocks).await?;
    }
    Ok(blocks)
}

pub async fn read<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
    readers: &Readers,
) -> Result<Standing, Error> {
    let joined = read_on::<C>(host, held, place, group).await?;
    let accounts = readers.accounts.clone().unwrap_or_default();
    let RoomPlan {
        live, open, owed, ..
    } = room_plan::<C>(host, held, &named(place, group), group, &accounts).await?;
    let mine = live && accounts.contains(&held.account);
    Ok(Standing {
        joined,
        owed: owed || group.behind,
        may_commit: mine && !readers.archived,
        lost: !joined && !open,
        within: emulation::<C>(held).is_some(),
    })
}

pub async fn commit<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<bool, Error> {
    let mut committed = false;
    while commit_once::<C>(host, held, place).await? {
        committed = true;
    }
    Ok(committed)
}

async fn commit_once<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<bool, Error> {
    let committing = held.local.commits.turn(place);
    let _committing = committing.lock().await;
    let accounts = C::readers(host, place).await?.accounts.unwrap_or_default();
    let group = group_now::<C>(host, place).await?;
    if !read_on::<C>(host, held, place, &group).await? {
        return Err(waiting::<C>());
    }
    let named = named(place, &group);
    let room = room_plan::<C>(host, held, &named, &group, &accounts).await?;
    if !group.behind && !room.owed {
        return Ok(false);
    }
    if !room.live || !accounts.contains(&held.account) {
        return Err(wrong_state(C::WORDS.not_live));
    }
    let (commit, welcome) = {
        let keys = held.keys(host);
        let turn = keys.turn().await?;
        let made = proposed::<C>(&keys, held, &named, &room.plan, room.rotate).await;
        turn.end().await?;
        made?
    };
    let op = Op::Commit {
        resource: C::resource(place),
        commit,
        welcome,
    };
    let at = (generation_of(&group.group_id), group.epoch);
    let past = |next: &Group| (generation_of(&next.group_id), next.epoch) > at;
    match landed::<C>(host, place, op, past).await {
        Ok(next) => read_on::<C>(host, held, place, &next).await.map(|_| true),
        Err(refusal) => {
            if let Some(group) = self::group::<C>(host, place).await? {
                read_on::<C>(host, held, place, &group).await?;
            }
            Err(refusal)
        }
    }
}

async fn proposed<C: Client>(
    keys: &C::Keys<'_>,
    held: &Held<C>,
    named: &str,
    plan: &Plan,
    rotate: Option<[u8; 32]>,
) -> Result<Committed, Error> {
    let (place, adds, removes) = (named.to_owned(), plan.key_packages(), plan.removes.clone());
    match (keys.shared(place.clone()).await?, emulation::<C>(held)) {
        (false, _) => keys.propose(place, adds, removes).await,
        (true, Some(emulation)) => {
            (keys.propose_emulated(place, emulation, rotate, adds, removes)).await
        }
        (true, None) => Err(waiting::<C>()),
    }
}

async fn landed<C: Client>(
    host: &C::Host,
    place: &str,
    op: Op,
    done: impl Fn(&Group) -> bool,
) -> Result<Group, Error> {
    let shown = async || Ok::<_, Error>(group::<C>(host, place).await?.filter(&done));
    (C::landed(host, op, shown).await?).ok_or_else(|| wrong_state(C::WORDS.not_landed))
}

pub async fn seal<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<(), Error> {
    let op = Op::SealGroup {
        resource: C::resource(place),
    };
    let land = landed::<C>(host, place, op, |_| true);
    match mls_view::seal(host, held, place, land).await? {
        Some(_) => commit::<C>(host, held, place).await.map(|_| ()),
        None => Ok(()),
    }
}

pub async fn restart<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    ended: &Group,
) -> Result<(), Error> {
    let generation = generation_of(&ended.group_id) + 1;
    let op = Op::RestartGroup {
        resource: C::resource(place),
        generation,
    };
    let next = place_at(place, generation);
    let starting = held.local.commits.turn(&next);
    let _starting = starting.lock().await;
    let started = |group: &Group| generation_of(&group.group_id) >= generation;
    if started(&group_now::<C>(host, place).await?) {
        return Ok(());
    }
    let founded_before = held.keys(host).epoch(next.clone()).await?.is_some();
    if !founded_before {
        mls_view::found(host, held, &next).await?;
    }
    let land = landed::<C>(host, place, op, started);
    match mls_view::seal_founded(host, held, &next, land).await? {
        Some(_) => commit::<C>(host, held, place).await.map(|_| ()),
        None => Ok(()),
    }
}

async fn enter_or_start_again<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    mut group: Group,
) -> Result<Group, Error> {
    let at = |group: &Group| (generation_of(&group.group_id), group.epoch);
    let mut started = false;
    while !read_on::<C>(host, held, place, &group).await? {
        let mut now = group_now::<C>(host, place).await?;
        if at(&now) == at(&group) {
            if started {
                return Err(waiting::<C>());
            }
            restart::<C>(host, held, place, &group).await?;
            started = true;
            now = group_now::<C>(host, place).await?;
        }
        group = now;
    }
    Ok(group)
}

pub async fn post<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    owed: bool,
    post: Post,
) -> Result<Sent, Error> {
    match group::<C>(host, place).await? {
        None => {
            seal::<C>(host, held, place).await?;
            commit::<C>(host, held, place).await?;
        }
        Some(group) => {
            let owed = owed || group.behind;
            let entered = enter_or_start_again::<C>(host, held, place, group).await?;
            if owed || entered.behind {
                commit::<C>(host, held, place).await?;
            }
        }
    }
    let mut now = current::<C>(host, held, place).await?;
    if unbound::<C>(host, held, &now).await? {
        commit::<C>(host, held, place).await?;
        now = current::<C>(host, held, place).await?;
    }
    let said = SealedPost {
        message_id: post.message_id.clone(),
        blocks: post.blocks.clone(),
    };
    let plain = borsh::to_vec(&said).map_err(fault)?;
    let sent = sent_key(place, &post.message_id);
    let keys = held.keys(host);
    if keys.shared(now.clone()).await? {
        keep_blocks::<C>(host, held, &sent, &said.blocks).await?;
        return post_as_account::<C>(host, held, place, now, &plain, &post).await;
    }
    let turn = keys.turn().await?;
    let made = keys.say(now, plain).await;
    turn.end().await?;
    let message = made?;
    keep_blocks::<C>(host, held, &sent, &said.blocks).await?;
    let op = Op::PostMls {
        at: post.at,
        message_id: post.message_id,
        message,
        in_timeline: post.in_timeline,
    };
    Ok(C::submit(host, op).await)
}

async fn current<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<String, Error> {
    let entered = held.keys(host).cursor(entered_mark(place)).await?;
    Ok(place_at(place, entered))
}

async fn post_as_account<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    mut now: String,
    plain: &[u8],
    post: &Post,
) -> Result<Sent, Error> {
    loop {
        let sent = send_as_account::<C>(host, held, now, plain, post).await?;
        let taken = matches!(&sent, Sent::Refused(refusal)
            if refusal.message == conversations_contract::GENERATION_TAKEN);
        if !taken {
            return Ok(sent);
        }
        let group = group_now::<C>(host, place).await?;
        read_on::<C>(host, held, place, &group).await?;
        now = current::<C>(host, held, place).await?;
    }
}

async fn send_as_account<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    now: String,
    plain: &[u8],
    post: &Post,
) -> Result<Sent, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let said = keys.say_unconfirmed(now.clone(), plain.to_vec()).await;
    turn.end().await?;
    let said = said?;
    let generation_id =
        (said.generation_id).ok_or_else(|| fault("an account leaf's post names no generation"))?;
    let op = Op::PostAccountMls {
        at: post.at.clone(),
        message_id: post.message_id.clone(),
        message: said.message,
        in_timeline: post.in_timeline,
        generation_id,
    };
    let sent = C::submit(host, op).await;
    if let Sent::Refused(_) = sent {
        return Ok(sent);
    }
    let turn = keys.turn().await?;
    let confirmed = keys.confirm(now, said.epoch, said.generation).await;
    turn.end().await?;
    confirmed?;
    Ok(sent)
}
