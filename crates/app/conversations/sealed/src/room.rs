//! A sealed place as its people use it: its group read on in seq order through every start it had,
//! and the copy of the one another network orders beside it; posts sealed and opened, each change of
//! its readers committed, and the place started again.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use conversations_contract::{
    Address, Block, Group, KeptFile, Leaf, MlsRow, Op, PostedFile, Principal, SealedPost, Unsealed,
    generation_of, place_at,
};
use error::Error;
use futures::future::{LocalBoxFuture, try_join, try_join_all};
use futures::lock::{Mutex, OwnedMutexGuard};
use mls_keys::{Committed, Ending, Heard, Keys, Store};
use mls_view::{Device, Plan, fault};

use crate::across::{self, side_of};
use crate::archive::{self, History};
use crate::{
    Client, Held, Lost, PAGE, PEOPLE, Sealed, Sent, Unlanded, emulation, lost, named_generation,
    room_plan, unbound,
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
    let posts: Vec<&MlsRow> = (rows.iter().filter(|row| lost.contains(&row.seq))).collect();
    let mut history = History::of(posts.iter().filter_map(|&row| {
        let side = side_of(place, row);
        read_to.passed(place, &side, row.seq).then_some((side, row))
    }));
    for row in posts {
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
    let (_, has_committed) = commit_all::<C>(host, held, place).await?;
    Ok(has_committed)
}

/// What a commit is made of: where the group stands, and what is to change in it.
#[derive(PartialEq, Eq)]
struct Owed {
    at: (u64, u64),
    plan: Plan,
    rotate: Option<[u8; 32]>,
}

fn at(group: &Group) -> (u64, u64) {
    (generation_of(&group.group_id), group.epoch)
}

/// Commits until the group owes its readers nothing, and answers it as it then is, this device read on
/// in it, with whether a commit of its own landed. Any reader moves the group, so another's op may land
/// between this device's read and its commit. The network then refuses the commit, or this device cannot
/// make it, another of its windows having read the group on past it. The commit is made anew of what the
/// group is now, and a refusal stands only where that is what it was made of already. One that got no
/// answer may land yet, and another in its place would leave this device unable to follow it.
async fn commit_all<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<(Group, bool), Error> {
    let _turn = turn::<C>(host, held, place).await?;
    let mut has_committed = false;
    let mut refused: Option<(Owed, Error)> = None;
    loop {
        let accounts = C::readers(host, place).await?.accounts.unwrap_or_default();
        let (group, is_in) = entered::<C>(host, held, place).await?;
        if !is_in {
            return Err(waiting::<C>());
        }
        let named = named(place, &group);
        let Some(owed) = owed::<C>(host, held, &named, &group, &accounts).await? else {
            return Ok((group, has_committed));
        };
        match refused {
            Some((made_of, refusal)) if made_of == owed => return Err(refusal),
            _ => {}
        }
        let past = |next: &Group| at(next) > owed.at;
        let went = match committing::<C>(host, held, place, &named, &owed).await {
            Ok(commit) => landed::<C>(host, place, vec![commit], past).await,
            Err(refusal) => Err(Unlanded::Refused(refusal)),
        };
        refused = match went {
            Ok(_) => {
                has_committed = true;
                None
            }
            Err(Unlanded::Refused(refusal)) => Some((owed, refusal)),
            Err(Unlanded::Unanswered(error)) => return Err(error),
        };
    }
}

async fn owed<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    named: &str,
    group: &Group,
    accounts: &[u64],
) -> Result<Option<Owed>, Error> {
    let room = room_plan::<C>(host, held, named, group, accounts).await?;
    if !group.behind && !room.owed {
        return Ok(None);
    }
    if !room.live || !accounts.contains(&held.account) {
        return Err(wrong_state(C::words().not_live));
    }
    Ok(Some(Owed {
        at: at(group),
        plan: room.plan,
        rotate: room.rotate,
    }))
}

async fn committing<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    named: &str,
    owed: &Owed,
) -> Result<Op, Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let made = proposed::<C>(&keys, held, named, owed).await;
    turn.end().await?;
    let (commit, welcome) = made?;
    Ok(Op::Commit {
        resource: C::resource(place),
        commit,
        welcome,
    })
}

async fn proposed<C: Client>(
    keys: &C::Keys<'_>,
    held: &Held<C>,
    named: &str,
    owed: &Owed,
) -> Result<Committed, Error> {
    let Owed { at, plan, rotate } = owed;
    if keys.epoch(named.to_owned()).await? != Some(at.1) {
        return Err(fault("the group moved on from what the commit is made of"));
    }
    let (place, adds, removes) = (named.to_owned(), plan.key_packages(), plan.removes.clone());
    match (keys.shared(place.clone()).await?, emulation::<C>(held)) {
        (false, _) => keys.propose(place, adds, removes).await,
        (true, Some(emulation)) => {
            (keys.propose_emulated(place, emulation, *rotate, adds, removes)).await
        }
        (true, None) => Err(waiting::<C>()),
    }
}

async fn landed<C: Client>(
    host: &C::Host,
    place: &str,
    ops: Vec<Op>,
    done: impl Fn(&Group) -> bool,
) -> Result<Group, Unlanded> {
    let shown = async || Ok::<_, Error>(group::<C>(host, place).await?.filter(&done));
    let not_landed = || Unlanded::Refused(wrong_state(C::words().not_landed));
    (C::landed(host, ops, shown).await?).ok_or_else(not_landed)
}

pub async fn seal<C: Client>(host: &C::Host, held: &Held<C>, place: &str) -> Result<(), Error> {
    start::<C>(host, held, place, 0).await.map(drop)
}

pub async fn restart<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    ended: &Group,
) -> Result<(), Error> {
    let next = generation_of(&ended.group_id) + 1;
    start::<C>(host, held, place, next).await.map(drop)
}

/// Starts a generation of a place's group, and answers whether the one that stands is this device's.
/// Its first commit goes in the same op, so no reader ever finds a group that its founder is alone
/// in. The start goes without one where the network refused it with this very commit, and where this
/// device keeps the commit of a start it knows no end of: that one may still land, and is followed by
/// that commit alone.
///
/// It is a box of its own since the compiler lays out only so many futures one inside another, and a
/// start waits on all that a commit does.
fn start<'a, C: Client>(
    host: &'a C::Host,
    held: &'a Held<C>,
    place: &'a str,
    generation: u64,
) -> LocalBoxFuture<'a, Result<bool, Error>> {
    Box::pin(async move {
        let next = place_at(place, generation);
        let has_started = |group: &Group| generation_of(&group.group_id) >= generation;
        let is_ours = {
            let _turn = turn::<C>(host, held, place).await?;
            let mut refused: Option<Owed> = None;
            loop {
                let group = group::<C>(host, place).await?;
                if group.as_ref().is_some_and(has_started) {
                    return Ok(false);
                }
                let may_land_yet = held.keys(host).pending(next.clone()).await?.is_some();
                let first = match may_land_yet {
                    true => None,
                    false => founded::<C>(host, held, place, &next).await?,
                };
                let first = first.filter(|owed| refused.as_ref() != Some(owed));
                let mut ops = vec![starting::<C>(place, generation)];
                if let Some(owed) = &first {
                    ops.push(committing::<C>(host, held, place, &next, owed).await?);
                }
                let unlanded = match landed::<C>(host, place, ops, has_started).await {
                    Ok(_) => break true,
                    Err(unlanded) => unlanded,
                };
                if mls_view::follow_what_stands(host, held, &next).await? {
                    break false;
                }
                match (unlanded, first) {
                    (Unlanded::Refused(_), Some(owed)) => {
                        lets_go_of_its_commit::<C>(host, held, &next).await?;
                        refused = Some(owed);
                    }
                    (unlanded, _) => return Err(unlanded.into()),
                }
            }
        };
        if is_ours {
            commit::<C>(host, held, place).await?;
        }
        Ok(is_ours)
    })
}

/// Lets go of this device's commit at a place, which no block can carry any more.
async fn lets_go_of_its_commit<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<(), Error> {
    let keys = held.keys(host);
    let turn = keys.turn().await?;
    let settled = keys.settle(place.to_owned(), false).await;
    turn.end().await?;
    settled
}

fn starting<C: Client>(place: &str, generation: u64) -> Op {
    let resource = C::resource(place);
    match generation {
        0 => Op::SealGroup { resource },
        _ => Op::RestartGroup {
            resource,
            generation,
        },
    }
}

/// Founds a group on this device, or takes the one an earlier start left here, and answers what it owes
/// its readers while its founder is alone in it.
async fn founded<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    next: &str,
) -> Result<Option<Owed>, Error> {
    let accounts = C::readers(host, place).await?.accounts.unwrap_or_default();
    let key = held.keys(host).signature_key().await?;
    let mine = mls_view::targets_of::<Sealed<C>>(host, &[held.account], &PEOPLE).await?;
    let mut mine = mine.into_values().flatten();
    let own = mine.find(|device| device.mls_signature_key == key);
    let own = own.ok_or_else(|| wrong_state(C::words().not_live))?;
    let founder = Leaf {
        device: own.device,
        account: held.account,
        mls_signature_key: key,
        added: 0,
        rejoining: false,
    };
    let alone = Group {
        group_id: Vec::new(),
        epoch: 0,
        leaves: vec![Some(founder)],
        behind: accounts.iter().any(|account| *account != held.account),
        seated: Vec::new(),
    };
    across::name_next::<C>(host, held, place, next).await?;
    mls_view::found(host, held, next).await?;
    owed::<C>(host, held, next, &alone, &accounts).await
}

async fn seats_both<C: Client>(host: &C::Host, place: &str, group: &Group) -> Result<bool, Error> {
    let readers = C::readers(host, place).await?;
    let holds =
        |account: &u64| (group.leaves.iter().flatten()).any(|leaf| leaf.account == *account);
    let mut both = readers.accounts.iter().flatten();
    Ok(!readers.direct || both.all(holds))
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

/// The group a place has now, and whether this device is in it, read on to where it stands. One that
/// moved while this device read on in it is read again.
async fn entered<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<(Group, bool), Error> {
    let mut group = group_now::<C>(host, place).await?;
    while !enters_to_speak::<C>(host, held, place, &group).await? {
        let now = group_now::<C>(host, place).await?;
        if at(&now) == at(&group) {
            return Ok((group, false));
        }
        group = now;
    }
    Ok((group, true))
}

async fn enter_or_start_again<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
) -> Result<Group, Error> {
    let mut is_ours = false;
    loop {
        let (group, is_in) = entered::<C>(host, held, place).await?;
        if is_in {
            return Ok(group);
        }
        if is_ours {
            return Err(waiting::<C>());
        }
        is_ours = start::<C>(host, held, place, at(&group).0 + 1).await?;
    }
}

/// The group a post is sealed to: this device in it, and every change it owes its readers made.
async fn enter_to_speak<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    owed: bool,
) -> Result<Group, Error> {
    match group::<C>(host, place).await? {
        None => seal::<C>(host, held, place).await?,
        Some(group) => {
            if across::refused_there::<C>(host, place).await? {
                restart::<C>(host, held, place, &group).await?;
            }
        }
    }
    let group = enter_or_start_again::<C>(host, held, place).await?;
    let owes = owed || group.behind || unbound::<C>(host, held, &named(place, &group)).await?;
    match owes {
        true => Ok(commit_all::<C>(host, held, place).await?.0),
        false => Ok(group),
    }
}

/// Seals a post to a place's group and sends it. Any reader moves the group, so another's op may land
/// between the sealing and the post, which the network then refuses: the post is sealed anew to who is
/// in the group now, and a refusal stands only where that is the group it was sealed to already. A
/// refused post is nowhere, and all it is sent as bears one id, so it is said once.
pub async fn post<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    place: &str,
    owed: bool,
    post: Post,
) -> Result<Posted, Error> {
    let sealed = SealedPost {
        message_id: post.message_id.clone(),
        said: Unsealed {
            blocks: post.blocks.clone(),
            files: post.files.iter().map(|kept| kept.file.clone()).collect(),
        },
    };
    let plain = borsh::to_vec(&sealed).map_err(fault)?;
    let sent = sent_key(place, &post.message_id);
    let mut refused: Option<(Group, Error)> = None;
    loop {
        let owes = owed || refused.is_some();
        let group = enter_to_speak::<C>(host, held, place, owes).await?;
        match refused {
            Some((sealed_to, refusal)) if sealed_to == group => {
                return Ok(Posted::Sent(Sent::Refused(refusal)));
            }
            _ => {}
        }
        if !seats_both::<C>(host, place, &group).await? {
            return Ok(Posted::Unseated);
        }
        keep_said::<C>(host, held, &sent, &sealed.said).await?;
        refused = match say::<C>(host, held, named(place, &group), &plain, &post).await? {
            Sent::Refused(refusal) => {
                let is_taken = refusal.message == conversations_contract::GENERATION_TAKEN;
                (!is_taken).then_some((group, refusal))
            }
            sent => return Ok(Posted::Sent(sent)),
        };
    }
}

async fn say<C: Client>(
    host: &C::Host,
    held: &Held<C>,
    now: String,
    plain: &[u8],
    post: &Post,
) -> Result<Sent, Error> {
    let keys = held.keys(host);
    if keys.shared(now.clone()).await? {
        return say_as_account::<C>(host, held, now, plain, post).await;
    }
    let turn = keys.turn().await?;
    let made = keys.say(now, plain.to_vec()).await;
    turn.end().await?;
    Ok(C::submit(host, op_of(post, made?, None)).await)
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

async fn say_as_account<C: Client>(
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
