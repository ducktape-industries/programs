//! The reader's own computers: what each does, for whom and what is in its way, as halo tells it and
//! in the words the programs that run there state themselves, and changing any of it (README).
use futures::future::try_join_all;
use halo_contract::{
    Asking, Capability, Contract as Halo, Grants, Op, Open, Placement, PlacementId, Removed, Share,
    ask, over_a_computer,
};
use program::requires::StatedOnAComputer;
use schedule_view::Reader;
use view::Ended;
use view::methods::Submit;
use view::prelude::*;
use vote_view::Undone;

use crate::statement;

/// The reader's computers, those that ask to be, the accounts the reader lends each of them to, and
/// what else runs on computers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Computers {
    pub mine: Vec<Computer>,
    pub asking: Vec<Asking>,
    pub lent: Vec<u64>,
    pub others: Vec<AtWork>,
}

/// A program that runs on computers with no switch on their pages: what it says it does there, where
/// its code says it, and how many computers run it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtWork {
    pub program: String,
    pub title: String,
    pub says: Option<String>,
    pub on: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub key: Vec<u8>,
    /// The key of the node on it, where it also keeps the chain and both keys said so (halo's `Beside`).
    pub node: Option<Vec<u8>>,
    pub since: u64,
    pub does: Vec<Does>,
    pub others: usize,
    /// What its owner may let the others do there.
    pub may: Vec<May>,
    /// The validators, and whoever they let place a program, may place it there too.
    pub network_places: bool,
    pub limits: Limits,
    /// Why the network takes nothing the computer writes; none where it does.
    pub unheard: Option<String>,
}

/// How much of a computer its owner lets the network use, none of a kind without a limit, and the most
/// it can be held to: none of a kind it can hold to no limit, and none at all where its release knows
/// no limits yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub share: Share,
    pub most: Option<Share>,
}

impl From<Open<halo_contract::Lent>> for Limits {
    fn from(lent: Open<halo_contract::Lent>) -> Limits {
        let lent = lent.read();
        let share = lent.as_ref().and_then(|lent| lent.share.read());
        Limits {
            share: share.unwrap_or_default(),
            most: lent.and_then(|lent| lent.most?.read()),
        }
    }
}

/// What a program with no switch there would do on a computer, and its owner's yes to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct May {
    pub program: String,
    pub title: String,
    /// What it asks for and has no yes to.
    pub asks: Vec<Capability>,
    pub may: Vec<Capability>,
    /// What it has that yes to, and the network has yet to let it ask for.
    pub waits: Vec<Capability>,
    pub runs: bool,
}

/// One thing a computer can do, and how it stands there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Does {
    pub program: String,
    pub title: String,
    pub says: String,
    pub for_owners: bool,
    pub stands: Stands,
    pub able: Able,
    /// What it asks for and has no yes to, which switching it on says.
    pub asks: Vec<Capability>,
    pub may: Vec<Capability>,
    /// What it has that yes to, and the network has yet to let it ask for.
    pub waits: Vec<Capability>,
    /// A vote may place it there for everyone, as nobody may what runs any command: that would hand them
    /// the computer.
    pub takes_a_vote: bool,
}

/// Whether a computer can do what a program needs of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Able {
    Yes,
    /// Not all of it: what a program runs without there, in the computer's own words.
    Partly(Vec<String>),
    /// Why not, in the computer's own words; none while it has not said.
    No(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Off,
    /// Whom it answers, and why it does not run there where that is not what the computer is unable
    /// to do.
    On {
        slot: PlacementId,
        answers: Answers,
        fails: Option<String>,
    },
}

/// Whom a program on a computer answers, its owner always among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answers {
    Anyone,
    /// Every agent of the owner's and whoever they lend their computers to, whichever those are at
    /// each call, and the accounts named beside them.
    ItsOwners {
        beside: Vec<u64>,
    },
    Named(Vec<u64>),
}

/// The programs that run on computers: those with a switch on their pages, and the others by title.
struct Running {
    switched: Vec<Switched>,
    others: Vec<Other>,
}

struct Switched {
    program: String,
    words: StatedOnAComputer,
    needs: Vec<Capability>,
    /// What its code needs over a computer that the network does not let it ask for, as after an update.
    unlet: Vec<Capability>,
}

struct Other {
    program: String,
    words: Option<StatedOnAComputer>,
    unlet: Vec<Capability>,
}

/// How what a program asks for on a computer stands with that computer's owner.
struct Said {
    asks: Vec<Capability>,
    may: Vec<Capability>,
    waits: Vec<Capability>,
}

impl Other {
    fn title(&self) -> &str {
        let title = self.words.as_ref().map(|words| words.title.as_str());
        title.unwrap_or(&self.program)
    }
}

impl Running {
    fn has_an_unlet(&self) -> bool {
        let switched = self.switched.iter().map(|switched| &switched.unlet);
        let mut each = switched.chain(self.others.iter().map(|other| &other.unlet));
        each.any(|unlet| !unlet.is_empty())
    }
}

impl Said {
    fn of(row: &halo_contract::Does, unlet: &[Capability]) -> Self {
        let said = row.may.0.iter().copied();
        let (waits, may): (Vec<_>, Vec<_>) = said.partition(|power| unlet.contains(power));
        let unasked = unlet.iter().filter(|power| !waits.contains(power));
        Self {
            asks: unsaid(row).into_iter().chain(unasked.copied()).collect(),
            may,
            waits,
        }
    }
}

impl Computers {
    pub fn of(&self, key: &[u8]) -> Option<&Computer> {
        self.mine.iter().find(|computer| computer.key == key)
    }

    pub fn asks(&self, key: &[u8]) -> Option<&Asking> {
        self.asking.iter().find(|node| node.key == key)
    }

    pub fn holds(&self, key: &[u8]) -> bool {
        self.of(key).is_some() || self.asks(key).is_some()
    }
}

impl Computer {
    pub fn runs(&self) -> usize {
        self.others + self.on().count()
    }

    pub fn on(&self) -> impl Iterator<Item = &Does> {
        let is_on = |does: &&Does| matches!(does.stands, Stands::On { .. });
        self.does.iter().filter(is_on)
    }

    pub fn does(&self, program: &str) -> Option<&Does> {
        self.does.iter().find(|does| does.program == program)
    }
}

impl May {
    fn of(row: &halo_contract::Does, other: &Other, unlet: &[Capability]) -> Option<Self> {
        let Said { asks, may, waits } = Said::of(row, unlet);
        let is_asked = !(row.asks.0.is_empty() && row.may.0.is_empty() && unlet.is_empty());
        is_asked.then(|| Self {
            program: row.program.clone(),
            title: other.title().to_owned(),
            asks,
            may,
            waits,
            runs: row.stands.is_some(),
        })
    }

    pub fn is_let(&self) -> bool {
        !(self.may.is_empty() && self.waits.is_empty())
    }
}

impl Able {
    /// A program runs without the part a computer cannot do.
    pub fn is_enough(&self) -> bool {
        !matches!(self, Able::No(_))
    }
}

impl Does {
    pub fn works(&self) -> bool {
        let runs = matches!(self.stands, Stands::On { fails: None, .. });
        runs && self.able.is_enough()
    }
}

impl Answers {
    pub(crate) fn of(stands: &halo_contract::Stands, owner: u64) -> Answers {
        let Some(callers) = &stands.callers else {
            return Answers::Anyone;
        };
        let others = callers.iter().copied().filter(|caller| *caller != owner);
        let others = others.collect();
        match stands.for_its_owner {
            true => Answers::ItsOwners { beside: others },
            false => Answers::Named(others),
        }
    }
}

pub async fn computers(host: Host, account: u64) -> Result<Computers, Error> {
    let owned = pages(|after| {
        let page = host.query(ask::NodesOf {
            owner: account,
            after,
            limit: None,
        });
        async move { page.await.map(|(_, nodes, next)| (nodes, next)) }
    });
    let asking = pages(|after| {
        let page = host.query(ask::Asking {
            account,
            after,
            limit: None,
        });
        async move { page.await.map(|(_, nodes, next)| (nodes, next)) }
    });
    let lent = lent_to(&host, account);
    let (mine, asking, lent) = futures::try_join!(owned, asking, lent)?;
    let asking = asking.iter().filter_map(|asking| asking.read()).collect();
    if mine.is_empty() {
        return Ok(Computers {
            asking,
            lent,
            ..Computers::default()
        });
    }
    let running = running(&host).await?;
    let read = mine
        .into_iter()
        .map(|node| computer(&host, account, node.key, node.since, &running));
    let others = running.others.iter().map(|other| at_work(&host, other));
    let (mine, others) = futures::try_join!(try_join_all(read), try_join_all(others))?;
    Ok(Computers {
        mine: mine.into_iter().flatten().collect(),
        asking,
        lent,
        others,
    })
}

/// Everyone `owner` lends each computer of theirs to, beside their agents.
pub(crate) async fn lent_to(host: &Host, owner: u64) -> Result<Vec<u64>, Error> {
    let lent = pages(|after| {
        let page = host.query(ask::LentTo {
            owner,
            after,
            limit: None,
        });
        async move { page.await.map(|(_, accounts, next)| (accounts, next)) }
    });
    lent.await
}

async fn pages<T, C, F>(mut ask: impl FnMut(Option<C>) -> F) -> Result<Vec<T>, Error>
where
    F: Future<Output = Result<(Vec<T>, Option<C>), Error>>,
{
    let (mut rows, mut after) = (Vec::new(), None);
    loop {
        let (page, next) = ask(after).await?;
        rows.extend(page);
        after = next;
        if after.is_none() {
            return Ok(rows);
        }
    }
}

async fn running(host: &Host) -> Result<Running, Error> {
    let rows = pages(|after| {
        let page = host.query(ask::GrantsOf { after, limit: None });
        async move { page.await.map(|(_, rows, next)| (rows, next)) }
    });
    let roster = host.query(programs_contract::ask::Roster);
    let (rows, (_, running, _)) = futures::try_join!(rows, roster)?;
    let code = |program: &String| {
        let entry = running.iter().find(|entry| entry.program == *program);
        entry.map(|entry| schedule_view::code_id(&entry.code))
    };
    let rows: Vec<_> = rows
        .into_iter()
        .filter_map(|row| Some((code(&row.program)?, row)))
        .collect();
    let read = rows.into_iter().map(|(code, row)| async move {
        let stated = statement(host, &code).await?;
        let needs = stated.as_ref().and_then(|stated| stated.halo.as_ref());
        let needs = needs.map_or(&[][..], |halo| halo.grants.as_slice());
        let unlet = unlet(host, &row.program, &row.grants.grants, needs).await?;
        Ok::<_, Error>((row, stated, unlet))
    });
    let (mut switched, mut others) = (Vec::new(), Vec::new());
    for (row, stated, unlet) in try_join_all(read).await? {
        let runs_on_none = stated.as_ref().is_some_and(|stated| stated.halo.is_none());
        let words = stated.and_then(|stated| stated.on_a_computer);
        match words {
            Some(words) if words.has_switch => switched.push(Switched {
                program: row.program,
                words,
                needs: [row.grants.grants, unlet.clone()].concat(),
                unlet,
            }),
            None if runs_on_none => {}
            words => others.push(Other {
                program: row.program,
                words,
                unlet,
            }),
        }
    }
    others.sort_by_cached_key(|other: &Other| other.title().to_lowercase());
    Ok(Running { switched, others })
}

/// Each of `asked` over a computer that neither `held`, the program's grants row, nor what its owners may
/// add to it lets it ask for. One this page is too old to name is left out: Software says so.
async fn unlet(
    host: &Host,
    program: &str,
    held: &[Capability],
    asked: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let is_new = |grant: &Capability| match grant {
        Capability::Other(_) => false,
        grant => over_a_computer(*grant) && !held.contains(grant),
    };
    let new: Vec<Capability> = asked.iter().copied().filter(is_new).collect();
    if new.is_empty() {
        return Ok(new);
    }
    let offered = crate::optional(host, program).await?.unwrap_or_default();
    let new = new.into_iter().filter(|grant| !offered.contains(grant));
    Ok(new.collect())
}

async fn slots_of(host: &Host, program: &str) -> Result<Vec<Placement>, Error> {
    pages(|after| {
        let page = host.query(ask::SlotsOf {
            program: program.to_owned(),
            after,
            limit: None,
        });
        async move { page.await.map(|(_, slots, next)| (slots, next)) }
    })
    .await
}

async fn at_work(host: &Host, other: &Other) -> Result<AtWork, Error> {
    let on = slots_of(host, &other.program).await?.len();
    Ok(AtWork {
        program: other.program.clone(),
        title: other.title().to_owned(),
        says: other.words.as_ref().map(|words| words.says.clone()),
        on,
    })
}

pub(crate) async fn does_on(host: &Host, key: &[u8]) -> Result<Vec<halo_contract::Does>, Error> {
    let rows = pages(|after| {
        let page = host.query(ask::Does {
            node: key.to_vec(),
            after,
            limit: None,
        });
        async move { page.await.map(|(_, programs, next)| (programs, next)) }
    });
    let rows = rows.await?;
    Ok(rows.iter().filter_map(|row| row.read()).collect())
}

async fn computer(
    host: &Host,
    owner: u64,
    key: Vec<u8>,
    since: u64,
    running: &Running,
) -> Result<Option<Computer>, Error> {
    let node = host.query(ask::Beside { key: key.clone() });
    let writes = host.query(ask::Writes { key: key.clone() });
    let hosting = host.query(ask::Hosting { key: key.clone() });
    let can = host.query(ask::Machine { key: key.clone() });
    let lent = host.query(ask::Lent { node: key.clone() });
    let (rows, node, hosting, writes, can, lent) =
        futures::try_join!(does_on(host, &key), node, hosting, writes, can, lent)?;
    let can = can.unwrap_or_default();
    let Some(hosting) = hosting else {
        return Ok(None);
    };
    let says_each = running.has_an_unlet() && keeps_a_yes_for_each(host, &key).await?;
    let shown = |unlet: &[Capability]| match says_each {
        true => unlet.to_vec(),
        false => Vec::new(),
    };
    let mut does = Vec::new();
    for stated in &running.switched {
        let (program, words) = (&stated.program, &stated.words);
        let Some(row) = rows.iter().find(|row| row.program == *program) else {
            continue;
        };
        let stands = match &row.stands {
            Some(stands) => Stands::On {
                slot: stands.id,
                answers: Answers::of(stands, owner),
                fails: (stands.unrunnable.clone()).or_else(|| not_allowed(&row.kept_back)),
            },
            None => Stands::Off,
        };
        let could = [row.asks.0.as_slice(), &row.may.0].concat();
        let runs_any_command = stated.needs.iter().chain(&could);
        let runs_any_command = runs_any_command
            .copied()
            .any(|does| does == Capability::Shell);
        let Said { asks, may, waits } = Said::of(row, &shown(&stated.unlet));
        does.push(Does {
            program: program.clone(),
            title: words.title.clone(),
            says: words.says.clone(),
            for_owners: row.for_owners,
            stands,
            able: able(&row.lacks, &can),
            asks,
            may,
            waits,
            takes_a_vote: !runs_any_command && crate::takes_a_vote(&hosting, &stated.needs, &could),
        });
    }
    let is_switched = |program: &String| {
        let mut switched = running.switched.iter();
        switched.any(|switched| switched.program == *program)
    };
    let may = running.others.iter().filter_map(|other| {
        let row = rows.iter().find(|row| row.program == other.program)?;
        May::of(row, other, &shown(&other.unlet))
    });
    let others = rows.iter().filter(|row| row.stands.is_some());
    let others = others.filter(|row| !is_switched(&row.program)).count();
    Ok(Some(Computer {
        key,
        node,
        since,
        does,
        others,
        may: may.collect(),
        network_places: hosting.chain_places,
        limits: lent.map(Limits::from).unwrap_or_default(),
        unheard: writes.and_then(|writes| writes.why),
    }))
}

/// Whether the network's halo keeps its owner's yes for each program: an older one has nowhere to put a
/// yes to what it does not hand out yet.
async fn keeps_a_yes_for_each(host: &Host, node: &[u8]) -> Result<bool, Error> {
    let asked = ask::May {
        node: node.to_vec(),
        after: None,
        limit: Some(1),
    };
    Ok(host.query_where_known(asked).await?.is_some())
}

/// What the program asks for there and its owner has not said yes to, with what it needs to speak to
/// the network where they took that back too.
fn unsaid(row: &halo_contract::Does) -> Vec<Capability> {
    let needed = row.kept_back.iter();
    let needed = needed.filter(|grant| !row.asks.0.contains(grant));
    row.asks.0.iter().chain(needed).copied().collect()
}

fn not_allowed(kept_back: &[Capability]) -> Option<String> {
    let barred = design::powers(kept_back);
    (!barred.is_empty()).then(|| say!(you_do_not_allow_it, barred))
}

pub(crate) fn each_once(told: impl Iterator<Item = String>) -> Vec<String> {
    let mut whys: Vec<String> = Vec::new();
    for why in told {
        if !whys.contains(&why) {
            whys.push(why);
        }
    }
    whys
}

/// halo lists what a computer does in part, which `can` holds, beside what it cannot do.
pub(crate) fn able(lacks: &[(Capability, Option<String>)], can: &[Capability]) -> Able {
    let whys = |of: Vec<&(Capability, Option<String>)>| {
        let whys = of.into_iter().filter_map(|(_, why)| why.as_ref());
        each_once(whys.map(|why| why.trim_end_matches('.').to_owned()))
    };
    let (partly, none): (Vec<_>, Vec<_>) = lacks.iter().partition(|(grant, _)| can.contains(grant));
    match (none.is_empty(), partly.is_empty()) {
        (false, _) => Able::No(whys(none)),
        (true, false) => Able::Partly(whys(partly)),
        (true, true) => Able::Yes,
    }
}

async fn sent(host: &Host, op: Op) -> Result<(), Undone> {
    crate::kept(&host.ask::<Submit<Halo>>(op).await)
}

pub async fn switch_on(
    host: Host,
    reader: Reader,
    key: Vec<u8>,
    does: Does,
    named: Vec<u64>,
) -> Result<(), Undone> {
    let there = (key.as_slice(), does.program.as_str());
    let passes = match does.takes_a_vote {
        true => crate::passes_alone(&host, &reader).await,
        false => Ok(false),
    };
    let is_for_everyone = passes.map_err(|error| design::sentence(&error))?;
    let owner = reader.account.unwrap_or_default();
    let asks = crate::may_ask(&does.asks, !is_for_everyone);
    if is_for_everyone {
        let place = crate::place_on(there);
        return allowed(&host, &reader, there, &asks, None, Some(place)).await;
    }
    let callers = (!does.for_owners).then(|| with_its_owner(owner, named));
    let place = place_for(there, callers);
    allowed(&host, &reader, there, &asks, Some(place), None).await
}

pub(crate) fn letting(node: &[u8], program: &str, add: &[Capability], remove: &[Capability]) -> Op {
    Op::AllowProgram {
        node: node.to_vec(),
        program: program.to_owned(),
        add: add.to_vec(),
        remove: remove.to_vec(),
    }
}

/// The owner lets `program` do what it asks for there.
pub async fn lets(
    host: Host,
    reader: Reader,
    node: Vec<u8>,
    program: String,
    asks: Vec<Capability>,
) -> Result<(), Undone> {
    allowed(&host, &reader, (&node, &program), &asks, None, None).await
}

/// The owner's yes to all a program asks for on a computer, what places it there where that was pressed,
/// the owner's own or the network's, and the reader's vote for what the network has yet to let it ask
/// for, as one act.
async fn allowed(
    host: &Host,
    reader: &Reader,
    there: (&[u8], &str),
    asks: &[Capability],
    place: Option<Op>,
    network_places: Option<Op>,
) -> Result<(), Undone> {
    let lets = let_with_yes(host, reader, there, asks).await;
    let lets = lets.map_err(|error| design::sentence(&error))?;
    let networks = lets.into_iter().chain(network_places).collect();
    crate::in_one_act(host, there, asks, place, networks).await
}

/// What the vote lets with that yes: that `program` ask computers for what of `asks` the network does
/// not let it yet, where the reader's votes pass it alone and every other computer that runs it has its
/// owner's yes already: halo takes it no sooner. Until then the yes stands by itself, and Software
/// offers that vote.
async fn let_with_yes(
    host: &Host,
    reader: &Reader,
    (node, program): (&[u8], &str),
    asks: &[Capability],
) -> Result<Option<Op>, Error> {
    let held = ask::Grants {
        program: program.to_owned(),
    };
    let held = host.query(held).await?.unwrap_or_default().grants;
    let unlet = unlet(host, program, &held, asks).await?;
    if unlet.is_empty() {
        return Ok(None);
    }
    if !crate::passes_alone(host, reader).await? {
        return Ok(None);
    }
    let slots = slots_of(host, program).await?;
    for other in slots.iter().filter(|slot| slot.node != node) {
        let may = crate::may(host, &other.node, program).await?;
        let may = may.unwrap_or_default();
        if unlet.iter().any(|power| !may.contains(power)) {
            return Ok(None);
        }
    }
    Ok(Some(Op::ChangeGrants {
        program: program.to_owned(),
        add: Grants {
            grants: unlet,
            targets: Vec::new(),
        },
        remove: Grants::default(),
    }))
}

/// The owner takes back what they let `program` do there.
pub async fn takes_back(
    host: Host,
    node: Vec<u8>,
    program: String,
    may: Vec<Capability>,
) -> Result<(), Undone> {
    sent(&host, letting(&node, &program, &[], &may)).await
}

/// Its owner places it: for the accounts named, or with none for themselves, all their agents and whom they
/// lend their computers to.
pub(crate) fn place_for((node, program): (&[u8], &str), callers: Option<Vec<u64>>) -> Op {
    Op::PlaceFor {
        node: node.to_vec(),
        program: program.to_owned(),
        callers,
    }
}

fn with_its_owner(owner: u64, named: Vec<u64>) -> Vec<u64> {
    [owner].into_iter().chain(named).collect()
}

pub async fn let_network_place(host: Host, node: Vec<u8>, attached: bool) -> Result<(), Undone> {
    sent(&host, Op::Attach { node, attached }).await
}

/// Lets the network use `to` of the computer, whole: a kind left out has no limit.
pub async fn limit_use(host: Host, node: Vec<u8>, to: Share) -> Result<(), Undone> {
    let to = Open::of(&to);
    sent(&host, Op::LimitUse { node, to }).await
}

/// Whom a program on a computer answers, and the accounts its owner lends every computer of theirs
/// to, which is said once for all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whom {
    pub answers: Answers,
    pub lent: Vec<u64>,
}

pub async fn answer(
    host: Host,
    (owner, key, program): (u64, Vec<u8>, String),
    slot: PlacementId,
    now: Whom,
    then: Whom,
) -> Result<(), Undone> {
    let (add, remove) = (beyond(&then.lent, &now.lent), beyond(&now.lent, &then.lent));
    let lends_as_before = add.is_empty() && remove.is_empty();
    if !lends_as_before {
        sent(&host, Op::LendTo { add, remove }).await?;
    }
    match (now.answers, then.answers) {
        (Answers::ItsOwners { beside: now }, Answers::ItsOwners { beside: then })
        | (Answers::Named(now), Answers::Named(then)) => names(&host, slot, &now, &then).await,
        (_, Answers::Anyone) => Ok(()),
        (_, Answers::ItsOwners { beside }) => {
            sent(&host, place_for((&key, &program), None)).await?;
            names(&host, slot, &[], &beside).await
        }
        (_, Answers::Named(named)) => {
            let only_these = with_its_owner(owner, named);
            sent(&host, place_for((&key, &program), Some(only_these))).await
        }
    }
}

fn beyond(these: &[u64], those: &[u64]) -> Vec<u64> {
    let each = these.iter().copied();
    each.filter(|account| !those.contains(account)).collect()
}

async fn names(host: &Host, slot: PlacementId, now: &[u64], then: &[u64]) -> Result<(), Undone> {
    let (add_callers, remove_callers) = (beyond(then, now), beyond(now, then));
    let names_the_same = add_callers.is_empty() && remove_callers.is_empty();
    if names_the_same {
        return Ok(());
    }
    let change = Op::ChangeTerms {
        id: slot,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: None,
        add_callers,
        remove_callers,
    };
    sent(host, change).await
}

pub async fn switch_off(host: Host, slot: PlacementId) -> Result<(), Undone> {
    sent(&host, Op::Unplace { id: slot }).await
}

pub async fn take(host: Host, node: Vec<u8>) -> Result<(), Undone> {
    sent(&host, Op::Claim { node }).await
}

pub async fn take_out(host: Host, node: Vec<u8>) -> Result<(), Undone> {
    sent(&host, Op::TakeOut { node }).await
}

pub async fn turn_away(host: Host, node: Vec<u8>) -> Result<(), Undone> {
    loop {
        let unlist = Op::Unlist { node: node.clone() };
        let answer = host.ask::<Submit<Halo>>(unlist).await;
        let ended = host.ended(halo_contract::PROGRAM, answer).await;
        let Ended::Applied(output) = &ended else {
            return Err(Undone::at_the_end(&ended).unwrap_or_default());
        };
        let left = abi::decode::<Removed>(output);
        if !left.is_ok_and(|removed| removed.more) {
            return Ok(());
        }
    }
}
