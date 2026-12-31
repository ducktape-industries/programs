//! A sealed place as its people use it: its group read on in seq order through every start it had,
//! and the copy of the one another network orders beside it; posts sealed and opened, each change of
//! its readers committed, and the place started again.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use conversations_contract::{
    Address, Block, Group, KeptFile, MlsRow, Op, PostedFile, Principal, SealedPost, Unsealed,
    generation_of, place_at,
};
use error::Error;
use futures::future::{try_join, try_join_all};
use futures::lock::{Mutex, OwnedMutexGuard};
use mls_keys::{Committed, Ending, Heard, Keys, Store};
use mls_view::{Device, Plan, fault};

use crate::across::{self, side_of};
use crate::archive::{self, History};
use crate::{
    Client, Held, Lost, PAGE, Sent, emulation, lost, named_generation, room_plan, unbound,
};

pub struct Words {
    pub unopened: &'static str,
    pub waits: &'static str,
    pub not_live: &'static str,
    pub not_landed: &'static str,
}

/// Who reads a place, and whether they are the two people of a direct one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Readers {
    pub accounts: Option<Vec<u64>>,
    pub direct: bool,
    pub archived: bool,
}

#[derive(Clone)]
pub struct Post {
    pub at: Address,
    pub message_id: String,
    pub blocks: Vec<Block>,
    pub in_timeline: bool,
    /// Each file `blocks` attach.
    pub files: Vec<KeptFile>,
}

/// What became of a post.
pub enum Posted {
    Sent(Sent),
    /// The other person of a direct place offers no key to seat them by, so nothing was sealed.
    Unseated,
}

pub enum Opened {
    Said(Unsealed),
    Later,
    Unopenable,
}

/// How this device stands in a sealed place: `joined` in the group it posts to, or in the copy of
/// the other network's before there is one; `reads_all` once every post there can be read here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    pub joined: bool,
    pub reads_all: bool,
    pub within: bool,
}

/// A place read on: the group this network orders there, whether the other network orders one, and how
/// this device stands in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub group: Option<Group>,
    pub there: bool,
    pub standing: Standing,
}

/// What a place's group owes and what this device may do about it: `owed` where the group lacks someone
/// or something, `may_commit` where this device may commit it, `lost` why nobody is left who could let
/// this device in, where that is so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dues {
    pub owed: bool,
    pub may_commit: bool,
    pub lost: Option<Lost>,
}

/// One group of a place, and the first page of what was posted there past what this device read, asked
/// beside the group.
struct Side {
    group: Group,
    rows: Vec<MlsRow>,
}

/// The turns at a place's group on a host whose windows share none.
#[derive(Default)]
pub(crate) struct Turns(RefCell<BTreeMap<String, Arc<Mutex<()>>>>);

struct Turn<T> {
    _device: Option<T>,
    _window: Option<OwnedMutexGuard<()>>,
}

/// This device's turn to change a place's group, held from the read a change is made of until what
/// was sent is read on. Its windows keep one state of the group and one commit on its way: a second
/// commit takes the place of the first, which then lands as one the device cannot follow.
async fn turn<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<Turn<<C::Host as Store>::Turn>, Error> {
    if host.shares_turns().await {
        return Ok(Turn {
            _device: Some(host.turn(&format!("mls/group/{place}")).await?),
            _window: None,
        });
    }
    let window = held.local.turns.of(place);
    Ok(Turn {
        _device: None,
        _window: Some(window.lock_owned().await),
    })
}

impl Turns {
    fn of(&self, place: &str) -> Arc<Mutex<()>> {
        let mut turns = self.0.borrow_mut();
        turns.entry(place.to_owned()).or_default().clone()
    }
}

fn wrong_state(said: &str) -> Error {
    Error::new("wrong_state", said)
}

fn waiting<C: Client>() -> Error {
    wrong_state(C::words().waits)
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

async fn keep_said<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    label: &str,
    said: &Unsealed,
) -> Result<(), Error> {
    let plain = borsh::to_vec(said).map_err(fault)?;
    let sealed = held.keys(host).seal(label.to_owned(), plain).await?;
    host.keep(label, sealed).await
}

async fn kept_said<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    label: &str,
) -> Result<Option<Unsealed>, Error> {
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
    let read = read_in_turn::<C>(host, held, (place, place), group, None).await;
    turn.end().await?;
    read
}

/// What was posted at a place past what this device read of the group it keeps as `at`.
async fn posted<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    (place, at): (&str, &str),
) -> Result<Vec<MlsRow>, Error> {
    let asked = conversations_contract::ask::MlsSealed {
        resource: C::resource(place),
        after: held.keys(host).cursor(at.to_owned()).await?,
        limit: PAGE,
    };
    host.query(asked).await
}

/// None as soon as the place is told to have no such group: one that seals nothing waits for no key.
async fn side<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    at: (&str, &str),
    group: impl Future<Output = Result<Option<Group>, Error>>,
) -> Result<Option<Side>, Error> {
    let group = async { (group.await.map_err(Some)).and_then(|group| group.ok_or(None)) };
    let rows = async { Ok(posted::<C>(host, held, at).await) };
    match try_join(group, rows).await {
        Ok((group, rows)) => Ok(Some(Side { group, rows: rows? })),
        Err(None) => Ok(None),
        Err(Some(fault)) => Err(fault),
    }
}

async fn read_side<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    at: (&str, &str),
    Side { group, rows }: Side,
) -> Result<(Group, bool), Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let read = read_in_turn::<C>(host, held, at, &group, Some(rows)).await;
    turn.end().await?;
    Ok((group, read?))
}

/// Reads a place on. Its posts open once this is over, so it asks nothing they do not need: what its
/// group owes is [`dues`].
pub async fn read<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<Read, Error> {
    let kept_there = across::there(place);
    let (here, there) = ((place, place), (place, kept_there.as_str()));
    let (side_here, side_there) = try_join(
        side::<C>(host, held, here, group::<C>(host, place)),
        side::<C>(host, held, there, across::group_there::<C>(host, place)),
    )
    .await?;
    let joined_there = match side_there {
        Some(side) => Some(read_side::<C>(host, held, there, side).await?.1),
        None => None,
    };
    let (group, joined_here) = match side_here {
        Some(side) => {
            let (group, joined) = read_side::<C>(host, held, here, side).await?;
            (Some(group), Some(joined))
        }
        None => (None, None),
    };
    let standing = Standing {
        joined: joined_here.or(joined_there).unwrap_or(false),
        reads_all: joined_there.unwrap_or(true),
        within: emulation::<C>(held).is_some(),
    };
    Ok(Read {
        group,
        there: joined_there.is_some(),
        standing,
    })
}

/// Reads one group on, in this device's turn. `beside` was asked beside the group: what another window
/// heard since is passed over, and where the group moved past it, what was posted is asked once more,
/// since a post of an epoch this device left opens only by its archive.
async fn read_in_turn<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    (place, at): (&str, &str),
    group: &Group,
    beside: Option<Vec<MlsRow>>,
) -> Result<bool, Error> {
    let keys = held.keys(host);
    let current = generation_of(&group.group_id);
    let now = place_at(at, current);
    let joined = mls_view::join(host, held, &now, group).await?;
    archive::keep::<C>(host, held, &now).await?;
    let mut ended = BTreeMap::new();
    let mut may_be_behind = beside.is_some();
    let mut rows = match beside {
        Some(rows) => rows,
        None => posted::<C>(host, held, (place, at)).await?,
    };
    loop {
        let read_to = keys.cursor(at.to_owned()).await?;
        for row in rows.iter().filter(|row| row.seq > read_to) {
            if side_of(place, row) != at {
                keys.read_to(at.to_owned(), row.seq).await?;
                continue;
            }
            let of = named_generation(row);
            if of > current {
                return Ok(false);
            }
            let named = place_at(at, of);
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
            keys.read_to(at.to_owned(), row.seq).await?;
        }
        let more = rows.len() >= PAGE as usize;
        let moved_past = joined && keys.epoch(now.clone()).await? < Some(group.epoch);
        let asks_again = more || (may_be_behind && moved_past);
        if !asks_again {
            break;
        }
        may_be_behind = false;
        rows = posted::<C>(host, held, (place, at)).await?;
    }
    if !joined {
        return Ok(false);
    }
    forget_ended::<C>(host, held, at, current).await?;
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
        true => kept_said::<C>(host, held, &sent).await?,
        false => None,
    };
    if let Some(said) = own {
        keep_said::<C>(host, held, &label, &said).await?;
        return host.remove(&sent).await;
    }
    let heard = (held.keys(host))
        .hear(named.to_owned(), row.message.clone())
        .await;
    let author = across::credential::<C>(host, held, place, &row.author).await?;
    let said = match heard {
        Ok(Heard::Said { plain, sender }) => said_in::<C>(author.as_deref(), row, &plain, &sender),
        _ => None,
    };
    keep_said::<C>(host, held, &label, &said.unwrap_or_else(unopened::<C>)).await
}

fn unopened<C: Client>() -> Unsealed {
    vec![Block::paragraph(C::words().unopened)].into()
}

fn said_in<C: Client>(
    author: Option<&[u8]>,
    row: &MlsRow,
    plain: &[u8],
    sender: &[u8],
) -> Option<Unsealed> {
    let written_as = across::written_as::<C>(row)?;
    SealedPost::opened(plain, sender, author?, written_as)
}

pub async fn kept_posts<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    seqs: &[u64],
) -> Result<BTreeMap<u64, Unsealed>, Error> {
    let unopened = unopened::<C>();
    let read = seqs.iter().map(|&seq| async move {
        let kept = kept_said::<C>(host, held, &post_key(place, seq)).await?;
        Ok::<_, Error>(kept.map(|said| (seq, said)))
    });
    let kept = try_join_all(read).await?.into_iter().flatten();
    Ok(kept.filter(|(_, said)| *said != unopened).collect())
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
        .map(|(seq, said)| (seq, Opened::Said(said)));
    Ok(kept.chain(read).collect())
}

async fn open_unread<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    unread: &[u64],
) -> Result<BTreeMap<u64, Opened>, Error> {
    let mut read_to = ReadTo::of::<C>(host, held, place).await?;
    let ahead: Vec<u64> = (unread.iter().copied())
        .filter(|seq| *seq > read_to.here.min(read_to.there))
        .collect();
    let mut opened = BTreeMap::new();
    if !ahead.is_empty() {
        read::<C>(host, held, place).await?;
        opened = kept_posts::<C>(host, held, place, &ahead).await?;
        read_to = ReadTo::of::<C>(host, held, place).await?;
    }
    let newest = read_to.here.max(read_to.there);
    let passed: Vec<u64> = (unread.iter().copied())
        .filter(|seq| !opened.contains_key(seq))
        .filter(|seq| *seq <= newest)
        .collect();
    let mut recovered = recover::<C>(host, held, place, &passed, read_to).await?;
    let as_opened = |&seq: &u64| {
        let closed = match seq <= newest {
            true => Opened::Unopenable,
            false => Opened::Later,
        };
        let read = opened.remove(&seq).map(Opened::Said);
        let read = read.or_else(|| recovered.remove(&seq));
        (seq, read.unwrap_or(closed))
    };
    Ok(unread.iter().map(as_opened).collect())
}

#[derive(Clone, Copy)]
struct ReadTo {
    here: u64,
    there: u64,
}

impl ReadTo {
    async fn of<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<ReadTo, Error> {
        let keys = held.keys(host);
        let here = keys.cursor(place.to_owned()).await?;
        let there = match C::between_networks(place) {
            true => keys.cursor(across::there(place)).await?,
            false => here,
        };
        Ok(ReadTo { here, there })
    }

    fn passed(self, place: &str, side: &str, seq: u64) -> bool {
        match side == place {
            true => seq <= self.here,
            false => seq <= self.there,
        }
    }
}

async fn recover<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    lost: &[u64],
    read_to: ReadTo,
) -> Result<BTreeMap<u64, Opened>, Error> {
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
        match recover_one::<C>(host, held, place, &mut history, row, read_to).await {
            Ok(Some(opened)) => {
                recovered.insert(row.seq, opened);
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
    read_to: ReadTo,
) -> Result<Option<Opened>, Error> {
    let side = side_of(place, row);
    if !read_to.passed(place, &side, row.seq) {
        return Ok(Some(Opened::Later));
    }
    let Some((plain, sender)) = history.open::<C>(host, held, &side, row).await? else {
        return Ok(None);
    };
    let author = across::credential::<C>(host, held, place, &row.author).await?;
    let Some(said) = said_in::<C>(author.as_deref(), row, &plain, &sender) else {
        return Ok(None);
    };
    keep_said::<C>(host, held, &post_key(place, row.seq), &said).await?;
    Ok(Some(Opened::Said(said)))
}

pub async fn dues<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
    joined: bool,
) -> Result<Dues, Error> {
    let readers = C::readers(host, place).await?;
    let accounts = readers.accounts.unwrap_or_default();
    let named = named(place, group);
    let plan = room_plan::<C>(host, held, &named, group, &accounts).await?;
    let mine = plan.live && accounts.contains(&held.account);
    let lost = match joined {
        true => None,
        false => lost::<C>(host, held, &named, group, &accounts).await?,
    };
    Ok(Dues {
        owed: plan.owed || group.behind,
        may_commit: mine && !readers.archived,
        lost,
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
    let _turn = turn::<C>(host, held, place).await?;
    let accounts = C::readers(host, place).await?.accounts.unwrap_or_default();
    let group = group_now::<C>(host, place).await?;
    if !enters_to_speak::<C>(host, held, place, &group).await? {
        return Err(waiting::<C>());
    }
    let named = named(place, &group);
    let room = room_plan::<C>(host, held, &named, &group, &accounts).await?;
    if !group.behind && !room.owed {
        return Ok(false);
    }
    if !room.live || !accounts.contains(&held.account) {
        return Err(wrong_state(C::words().not_live));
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
    (C::landed(host, op, shown).await?).ok_or_else(|| wrong_state(C::words().not_landed))
}

pub async fn seal<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<(), Error> {
    let is_ours = {
        let _turn = turn::<C>(host, held, place).await?;
        if group::<C>(host, place).await?.is_some() {
            return Ok(());
        }
        let op = Op::SealGroup {
            resource: C::resource(place),
        };
        across::name_next::<C>(host, held, place, place).await?;
        let land = landed::<C>(host, place, op, |_| true);
        mls_view::seal(host, held, place, land).await?.is_some()
    };
    match is_ours {
        true => commit::<C>(host, held, place).await.map(|_| ()),
        false => Ok(()),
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
    let started = |group: &Group| generation_of(&group.group_id) >= generation;
    let is_ours = {
        let _turn = turn::<C>(host, held, place).await?;
        if started(&group_now::<C>(host, place).await?) {
            return Ok(());
        }
        let founded_before = held.keys(host).epoch(next.clone()).await?.is_some();
        if !founded_before {
            across::name_next::<C>(host, held, place, &next).await?;
            mls_view::found(host, held, &next).await?;
        }
        let land = landed::<C>(host, place, op, started);
        let sealed = mls_view::seal_founded(host, held, &next, land).await?;
        sealed.is_some()
    };
    match is_ours {
        true => commit::<C>(host, held, place).await.map(|_| ()),
        false => Ok(()),
    }
}

async fn seats_both<C: Client>(host: &C::Host, place: &str) -> Result<bool, Error> {
    let readers = C::readers(host, place).await?;
    if !readers.direct {
        return Ok(true);
    }
    let group = group_now::<C>(host, place).await?;
    let holds =
        |account: &u64| (group.leaves.iter().flatten()).any(|leaf| leaf.account == *account);
    Ok(readers.accounts.iter().flatten().all(holds))
}

async fn enters_to_speak<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    group: &Group,
) -> Result<bool, Error> {
    if !read_on::<C>(host, held, place, group).await? {
        return Ok(false);
    }
    let stand = mls_view::stand(&held.keys(host), &named(place, group), group).await?;
    Ok(stand.is_some())
}

async fn enter_or_start_again<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    mut group: Group,
) -> Result<Group, Error> {
    let at = |group: &Group| (generation_of(&group.group_id), group.epoch);
    let mut started = false;
    while !enters_to_speak::<C>(host, held, place, &group).await? {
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
) -> Result<Posted, Error> {
    match group::<C>(host, place).await? {
        None => {
            seal::<C>(host, held, place).await?;
            commit::<C>(host, held, place).await?;
        }
        Some(mut group) => {
            if across::refused_there::<C>(host, place).await? {
                restart::<C>(host, held, place, &group).await?;
                group = group_now::<C>(host, place).await?;
            }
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
    if !seats_both::<C>(host, place).await? {
        return Ok(Posted::Unseated);
    }
    let sealed = SealedPost {
        message_id: post.message_id.clone(),
        said: Unsealed {
            blocks: post.blocks.clone(),
            files: post.files.iter().map(|kept| kept.file.clone()).collect(),
        },
    };
    let plain = borsh::to_vec(&sealed).map_err(fault)?;
    let sent = sent_key(place, &post.message_id);
    let keys = held.keys(host);
    if keys.shared(now.clone()).await? {
        keep_said::<C>(host, held, &sent, &sealed.said).await?;
        let sent = post_as_account::<C>(host, held, place, now, &plain, &post).await?;
        return Ok(Posted::Sent(sent));
    }
    let turn = keys.turn().await?;
    let made = keys.say(now, plain).await;
    turn.end().await?;
    let message = made?;
    keep_said::<C>(host, held, &sent, &sealed.said).await?;
    let op = op_of(&post, message, None);
    Ok(Posted::Sent(C::submit(host, op).await))
}

fn op_of(post: &Post, message: Vec<u8>, generation_id: Option<Vec<u8>>) -> Op {
    let (at, message_id) = (post.at.clone(), post.message_id.clone());
    let in_timeline = post.in_timeline;
    match (post.files.is_empty(), generation_id) {
        (false, generation_id) => Op::PostMlsFiles {
            at,
            message_id,
            message,
            in_timeline,
            generation_id,
            files: post.files.iter().map(PostedFile::from).collect(),
        },
        (true, None) => Op::PostMls {
            at,
            message_id,
            message,
            in_timeline,
        },
        (true, Some(generation_id)) => Op::PostAccountMls {
            at,
            message_id,
            message,
            in_timeline,
            generation_id,
        },
    }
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
    let op = op_of(post, said.message, Some(generation_id));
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
