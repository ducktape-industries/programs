//! The reader's own computers: what each does, for whom and what is in its way, as halo tells it and
//! in the words the programs that run there state themselves, and changing any of it (README).
use futures::future::try_join_all;
use halo_contract::{
    Asking, Capability, Contract as Halo, Hosting, Op, PlacementId, Removed, ask, asks_to,
};
use program::requires::{Serves, StatedOnAComputer};
use schedule_view::Reader;
use valset_contract::Contract as Valset;
use view::Ended;
use view::methods::Submit;
use view::prelude::*;
use vote_view::RoleVote;
use vote_view::open::{self, Open};

use crate::{motion, reopened, statement};

const GONE: &str = "This computer is not among the network's any more.";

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
    /// The titles of the others that run any command.
    pub others_by_command: Vec<String>,
    pub rules: Rules,
    /// Why the network takes nothing the computer writes; none where it does.
    pub unheard: Option<String>,
}

/// What a computer's owner allows there, whatever program asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    /// The validators, and whoever they let place a program, may place it there too.
    pub network_places: bool,
    /// A program placed there may run any command.
    pub any_command: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    NetworkPlaces,
    AnyCommand,
}

/// One thing a computer can do, and how it stands there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Does {
    pub program: String,
    pub title: String,
    pub says: String,
    pub serves: Serves,
    pub for_owners: bool,
    pub stands: Stands,
    pub able: Able,
    /// It works by running any command.
    pub by_command: bool,
    kept_back: Vec<Capability>,
}

/// Whether a computer can do what a program needs of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Able {
    Yes,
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
    /// The validators vote on it.
    Waits {
        votes: u64,
        needed: u64,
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

/// The programs that run on computers: those with a switch on their pages, the others by title, and
/// which of them all run any command.
struct Running {
    switched: Vec<Switched>,
    others: Vec<Other>,
    by_command: Vec<String>,
}

struct Switched {
    program: String,
    words: StatedOnAComputer,
    serves: Serves,
}

struct Other {
    program: String,
    words: Option<StatedOnAComputer>,
}

impl Other {
    fn title(&self) -> &str {
        let title = self.words.as_ref().map(|words| words.title.as_str());
        title.unwrap_or(&self.program)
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

impl Rules {
    pub fn allows(&self, rule: Rule) -> bool {
        match rule {
            Rule::NetworkPlaces => self.network_places,
            Rule::AnyCommand => self.any_command,
        }
    }
}

impl Does {
    pub fn works(&self) -> bool {
        let runs = matches!(self.stands, Stands::On { fails: None, .. });
        runs && self.able == Able::Yes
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
    let lent = pages(|after| {
        let page = host.query(ask::LentTo {
            owner: account,
            after,
            limit: None,
        });
        async move { page.await.map(|(_, accounts, next)| (accounts, next)) }
    });
    let (mine, asking, lent) = futures::try_join!(owned, asking, lent)?;
    let asking = asking.iter().filter_map(|asking| asking.read()).collect();
    if mine.is_empty() {
        return Ok(Computers {
            asking,
            lent,
            ..Computers::default()
        });
    }
    let (running, votes) = futures::try_join!(running(&host), open::read(&host, None))?;
    let read = mine
        .into_iter()
        .map(|node| computer(&host, account, node.key, node.since, &running, &votes));
    let others = running.others.iter().map(|other| at_work(&host, other));
    let (mine, others) = futures::try_join!(try_join_all(read), try_join_all(others))?;
    Ok(Computers {
        mine: mine.into_iter().flatten().collect(),
        asking,
        lent,
        others,
    })
}

pub async fn starts(host: &Host) -> Result<Vec<StatedOnAComputer>, Error> {
    let switched = running(host).await?.switched;
    let ruled = switched.into_iter().map(|stated| async move {
        let program = stated.program;
        let starts = host.query(ask::ForOwners { program }).await?;
        Ok::<_, Error>((starts == Some(true)).then_some(stated.words))
    });
    Ok(try_join_all(ruled).await?.into_iter().flatten().collect())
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
    let by_command = rows.iter().map(|(_, row)| row);
    let by_command = by_command.filter(|row| row.grants.grants.contains(&Capability::Shell));
    let by_command = by_command.map(|row| row.program.clone()).collect();
    let read = rows
        .into_iter()
        .map(|(code, row)| async move { Ok::<_, Error>((row, statement(host, &code).await?)) });
    let (mut switched, mut others) = (Vec::new(), Vec::new());
    for (row, stated) in try_join_all(read).await? {
        let runs_on_none = stated.as_ref().is_some_and(|stated| stated.halo.is_none());
        let words = stated.and_then(|stated| stated.on_a_computer);
        let serves = words.as_ref().and_then(|words| words.serves);
        match (words, serves) {
            (Some(words), Some(serves)) => switched.push(Switched {
                program: row.program,
                words,
                serves,
            }),
            (None, _) if runs_on_none => {}
            (words, _) => others.push(Other {
                program: row.program,
                words,
            }),
        }
    }
    others.sort_by_cached_key(|other: &Other| other.title().to_lowercase());
    Ok(Running {
        switched,
        others,
        by_command,
    })
}

async fn at_work(host: &Host, other: &Other) -> Result<AtWork, Error> {
    let slots = pages(|after| {
        let page = host.query(ask::SlotsOf {
            program: other.program.clone(),
            after,
            limit: None,
        });
        async move { page.await.map(|(_, slots, next)| (slots, next)) }
    });
    let on = slots.await?.len();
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
    votes: &Open,
) -> Result<Option<Computer>, Error> {
    let node = host.query(ask::Beside { key: key.clone() });
    let writes = host.query(ask::Writes { key: key.clone() });
    let hosting = hosting(host, &key);
    let (rows, node, hosting, writes) =
        futures::try_join!(does_on(host, &key), node, hosting, writes)?;
    let Some(hosting) = hosting else {
        return Ok(None);
    };
    let by_command = |program: &String| running.by_command.contains(program);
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
            None => waits(votes, &key, program),
        };
        does.push(Does {
            program: program.clone(),
            title: words.title.clone(),
            says: words.says.clone(),
            serves: stated.serves,
            for_owners: row.for_owners,
            stands,
            able: able(&row.lacks),
            by_command: by_command(program),
            kept_back: row.kept_back.clone(),
        });
    }
    let is_switched = |program: &String| {
        let mut switched = running.switched.iter();
        switched.any(|switched| switched.program == *program)
    };
    let stands = |program: &String| {
        let mut on = rows.iter().filter(|row| row.stands.is_some());
        on.any(|row| row.program == *program)
    };
    let others = rows.iter().filter(|row| row.stands.is_some());
    let others = others.filter(|row| !is_switched(&row.program)).count();
    let others_by_command = running.others.iter();
    let others_by_command =
        others_by_command.filter(|other| by_command(&other.program) && stands(&other.program));
    let others_by_command = others_by_command.map(|other| other.title().to_owned());
    Ok(Some(Computer {
        key,
        node,
        since,
        does,
        others,
        others_by_command: others_by_command.collect(),
        rules: Rules {
            network_places: hosting.chain_places,
            any_command: hosting.allowed.contains(&Capability::Shell),
        },
        unheard: writes.and_then(|writes| writes.why),
    }))
}

fn not_allowed(kept_back: &[Capability]) -> Option<String> {
    let barred = kept_back.iter();
    let barred: Vec<String> = barred.map(|grant| asks_to(*grant).to_lowercase()).collect();
    (!barred.is_empty()).then(|| {
        let barred = barred.join(", ");
        format!("you do not allow it to {barred}. Switch it off and on again to allow that")
    })
}

fn able(lacks: &[(Capability, Option<String>)]) -> Able {
    let mut whys: Vec<String> = Vec::new();
    for why in lacks.iter().filter_map(|(_, why)| why.as_ref()) {
        if !whys.contains(why) {
            whys.push(why.clone());
        }
    }
    match lacks.is_empty() {
        true => Able::Yes,
        false => Able::No(whys),
    }
}

fn placed(key: &[u8], program: &str) -> Op {
    Op::PlaceOn {
        node: key.to_vec(),
        program: program.to_owned(),
        folder: None,
    }
}

fn waits(votes: &Open, key: &[u8], program: &str) -> Stands {
    let motion = abi::encode(&motion(&placed(key, program)));
    let vote = votes.votes.iter().find(|vote| vote.motion == motion);
    vote.map_or(Stands::Off, |vote| Stands::Waits {
        votes: vote.voters.len() as u64,
        needed: votes.needed,
    })
}

async fn sent(host: &Host, op: Op) -> Result<(), String> {
    let answer = host.ask::<Submit<Halo>>(op).await;
    design::failure(&answer).map_or(Ok(()), Err)
}

fn refused(error: Error) -> String {
    design::sentence(&error)
}

pub async fn switch_on(
    host: Host,
    reader: Reader,
    key: Vec<u8>,
    does: Does,
    named: Vec<u64>,
    note: String,
) -> Result<(), String> {
    if does.serves == Serves::Everyone {
        opened(&host, &key, &does.kept_back).await?;
        return for_everyone(&host, &reader, placed(&key, &does.program), note).await;
    }
    let owner = reader.account.unwrap_or_default();
    let callers = match does.for_owners {
        true => Answers::ItsOwners { beside: Vec::new() },
        false => Answers::Named(named),
    };
    sent(&host, place_for(owner, &key, &does.program, callers)).await
}

fn place_for(owner: u64, key: &[u8], program: &str, answers: Answers) -> Op {
    let callers = match answers {
        Answers::Named(named) => Some([owner].into_iter().chain(named).collect()),
        Answers::ItsOwners { .. } | Answers::Anyone => None,
    };
    Op::PlaceFor {
        node: key.to_vec(),
        program: program.to_owned(),
        callers,
    }
}

async fn hosting(host: &Host, key: &[u8]) -> Result<Option<Hosting>, Error> {
    host.query(ask::Hosting { key: key.to_vec() }).await
}

async fn opened(host: &Host, key: &[u8], kept_back: &[Capability]) -> Result<(), String> {
    let hosting = hosting(host, key).await.map_err(refused)?;
    let hosting = hosting.ok_or_else(|| GONE.to_owned())?;
    if let Some(why) = reopened(host, key, &hosting.allowed, kept_back).await {
        return Err(why);
    }
    match hosting.chain_places {
        true => Ok(()),
        false => sent(host, ruled(key.to_vec(), Rule::NetworkPlaces, true)).await,
    }
}

fn ruled(node: Vec<u8>, rule: Rule, allowed: bool) -> Op {
    match rule {
        Rule::NetworkPlaces => Op::Attach {
            node,
            attached: allowed,
        },
        Rule::AnyCommand => {
            let shell = vec![Capability::Shell];
            let (add, remove) = match allowed {
                true => (shell, Vec::new()),
                false => (Vec::new(), shell),
            };
            Op::ChangeAllowed { node, add, remove }
        }
    }
}

pub async fn set_rule(host: Host, node: Vec<u8>, rule: Rule, allowed: bool) -> Result<(), String> {
    sent(&host, ruled(node, rule, allowed)).await
}

async fn for_everyone(host: &Host, reader: &Reader, op: Op, note: String) -> Result<(), String> {
    let motion = motion(&op);
    let voices = schedule_view::voices(host, reader).await.map_err(refused)?;
    if !voices.is_empty() {
        let open = schedule_view::motions(host).await.map_err(refused)?;
        let vote = schedule_view::cast(host, open.waits.vote(motion.clone())).await;
        match vote.map_err(|undone| undone.why)? {
            RoleVote::Applied => return Ok(()),
            RoleVote::Counted { .. } => {}
            other => return Err(other.message()),
        }
    }
    let asks = valset_contract::Op::Ask { motion, note };
    let answer = host.ask::<Submit<Valset>>(asks).await;
    design::failure(&answer).map_or(Ok(()), Err)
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
) -> Result<(), String> {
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
            let its_owners = Answers::ItsOwners { beside: Vec::new() };
            sent(&host, place_for(owner, &key, &program, its_owners)).await?;
            names(&host, slot, &[], &beside).await
        }
        (_, Answers::Named(named)) => {
            let only_these = Answers::Named(named);
            sent(&host, place_for(owner, &key, &program, only_these)).await
        }
    }
}

fn beyond(these: &[u64], those: &[u64]) -> Vec<u64> {
    let each = these.iter().copied();
    each.filter(|account| !those.contains(account)).collect()
}

async fn names(host: &Host, slot: PlacementId, now: &[u64], then: &[u64]) -> Result<(), String> {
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

pub async fn switch_off(host: Host, slot: PlacementId) -> Result<(), String> {
    sent(&host, Op::Unplace { id: slot }).await
}

pub async fn take(host: Host, node: Vec<u8>) -> Result<(), String> {
    sent(&host, Op::Claim { node }).await
}

pub async fn take_out(host: Host, node: Vec<u8>) -> Result<(), String> {
    sent(&host, Op::TakeOut { node }).await
}

pub async fn turn_away(host: Host, node: Vec<u8>) -> Result<(), String> {
    loop {
        let unlist = Op::Unlist { node: node.clone() };
        let answer = host.ask::<Submit<Halo>>(unlist).await;
        let ended = host.ended(halo_contract::PROGRAM, answer).await;
        let Ended::Applied(output) = &ended else {
            return Err(design::ended(&ended).unwrap_or_default());
        };
        let left = abi::decode::<Removed>(output);
        if !left.is_ok_and(|removed| removed.more) {
            return Ok(());
        }
    }
}
