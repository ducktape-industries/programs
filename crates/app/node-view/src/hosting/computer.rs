//! The reader's own computers: what stands on each, whom it answers and what is in its way, as halo tells it
//! and in the words the programs that run there state themselves, and changing any of it (README).
use computers_view::statement;
use futures::future::try_join_all;
use halo_contract::given::{self, is_nothing, with, with_all_that_opens, without};
use halo_contract::{
    Asking, Callers, Capability, Contract as Halo, Given, Grants, Logs, Op, Open, Placement,
    PlacementId, Removed, Share, Terms, ask,
};
use program::requires::{StatedOnAComputer, WorksFor};
use schedule_view::Reader;
use view::Ended;
use view::methods::Submit;
use view::prelude::*;
use vote_view::Undone;
use vote_view::open::Vote;

use super::network::{Says, in_one_act, motion, send_work};

/// The reader's computers, those that ask to be, and what runs on computers for the network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Computers {
    pub(crate) mine: Vec<Computer>,
    pub(crate) asking: Vec<Asking>,
    pub(crate) others: Vec<AtWork>,
    pub(crate) says: Says,
}

/// A program without a switch on the page of a computer it does not stand on: what it says it does there, where
/// its code says it, and how many computers run it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AtWork {
    pub(crate) program: String,
    pub(crate) title: String,
    pub(crate) says: Option<String>,
    pub(crate) on: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Computer {
    pub(crate) key: Vec<u8>,
    /// The key of the node on it, where it also keeps the chain and both keys said so (halo's `Beside`).
    pub(crate) node: Option<Vec<u8>>,
    pub(crate) since: u64,
    /// Everyone in the network may use every program on it.
    pub(crate) is_open: bool,
    pub(crate) does: Vec<Does>,
    pub(crate) unsent: Option<Unsent>,
    pub(crate) limits: Limits,
    pub(crate) logs: Option<Logs>,
    /// Why the network takes nothing the computer writes; none where it does.
    pub(crate) unheard: Option<String>,
}

/// The programs of a computer that answer everyone and get no work that names no computer, which the network
/// has yet to agree to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unsent {
    pub(crate) programs: Vec<String>,
    /// The vote on it that is open, and how many votes pass one.
    pub(crate) vote: Option<(Vote, u64)>,
}

/// How much of a computer its owner lets the network use, none of a kind without a limit, and the most
/// it can be held to: none of a kind it can hold to no limit, and none at all where its release knows
/// no limits yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) share: Share,
    pub(crate) most: Option<Share>,
}

/// What a program asks a computer's owner for and has no yes to, as after an update. A power halo has it ask for
/// by itself (`placing` leaves it out) is none of it: that comes with what needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Asks {
    pub(crate) gives: Given,
    /// What of it the network does not let the program ask for yet, and a vote can with the owner's yes: halo
    /// takes none before the owner of each other computer that runs it said yes to it too.
    pub(crate) for_the_vote: Grants,
}

/// One program on one computer, and how it stands there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Does {
    pub(crate) program: String,
    pub(crate) title: String,
    pub(crate) says: Option<String>,
    pub(crate) works_for: WorksFor,
    pub(crate) stands: Stands,
    pub(crate) able: Able,
    /// What putting it there lets it do.
    pub(crate) placing: Given,
    /// What it asks for beside what it may do there, as after an update.
    pub(crate) asks: Asks,
    /// All its owner lets it do there.
    given: Given,
    /// What of that the network has yet to let it ask for.
    pub(crate) waits: Given,
    /// It does not run there before its owner lets it do what it asks for.
    pub(crate) is_kept_back: bool,
}

/// Whether a computer can do what a program needs of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Able {
    Yes,
    /// Not all of it: what a program runs without there, in the computer's own words.
    Partly(Vec<String>),
    No {
        /// Why not, in the computer's own words.
        whys: Vec<String>,
        /// What it has not said why of: it is yet to, or its owner's file on it leaves that out.
        unsaid: Vec<Capability>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Stands {
    Off,
    On(Slot),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) id: PlacementId,
    /// Whom it answers now.
    pub(crate) answers: Answers,
    /// Whom it answers by its owner's own list: the same, but on a computer open to everyone, whose lists hold
    /// again once it is not.
    pub(crate) listed: Answers,
    /// What a call can want it by, and whether it takes no other.
    pub(crate) labels: Vec<String>,
    pub(crate) is_reserved: bool,
    /// Why it does not run there, where that is not what the computer is unable to do.
    pub(crate) fails: Option<String>,
}

/// Whom a program on a computer answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answers {
    Everyone,
    /// The accounts beside the computer's owner, and whether the owner is on the list too.
    Named {
        its_owner: bool,
        others: Vec<u64>,
    },
}

/// A program that runs on computers, by what its code states and what the network lets it ask for.
struct Running {
    program: String,
    words: Option<StatedOnAComputer>,
    unlet: Unlet,
}

/// What a program's code needs on a computer that the network does not let it ask for, as after an update,
/// and what the owner of each computer that runs it gave it.
#[derive(Default)]
struct Unlet {
    needs: Given,
    gave: Vec<(Vec<u8>, Given)>,
}

impl From<&halo_contract::Lent> for Limits {
    fn from(lent: &halo_contract::Lent) -> Limits {
        Limits {
            share: lent.share.read().unwrap_or_default(),
            most: lent.most.as_ref().and_then(Open::read),
        }
    }
}

impl Running {
    fn title(&self) -> &str {
        let title = self.words.as_ref().map(|words| words.title.as_str());
        title.unwrap_or(&self.program)
    }

    fn works_for(&self) -> WorksFor {
        let words = self.words.as_ref();
        words.map_or(WorksFor::Unasked, |words| words.works_for)
    }

    fn has_switch(&self) -> bool {
        self.works_for() == WorksFor::Named
    }

    fn says(&self) -> Option<String> {
        self.words.as_ref().map(|words| words.says.clone())
    }
}

impl Unlet {
    async fn read(host: &Host, program: &str, held: &Grants, asked: Grants) -> Result<Self, Error> {
        let needs = unlet(host, program, held, asked).await?;
        if is_nothing(&needs) {
            return Ok(Self::default());
        }
        let slots = slots_of(host, program).await?;
        let gave = slots.into_iter().map(|slot| async move {
            let there = does_there(host, &slot.node, program).await?;
            let gave = there.as_ref().map(given_there).unwrap_or_default();
            Ok::<_, Error>((slot.node, gave))
        });
        let gave = try_join_all(gave).await?;
        Ok(Self { needs, gave })
    }

    /// What of `add` has the yes of every owner but that of the computer `there`.
    fn for_the_vote(&self, there: &[u8], add: Given) -> Grants {
        let elsewhere = self.gave.iter().filter(|(node, _)| node != there);
        let elsewhere: Vec<&Given> = elsewhere.map(|(_, given)| given).collect();
        let Given {
            mut powers,
            mut targets,
            ..
        } = add;
        powers.retain(|power| elsewhere.iter().all(|given| given.has(*power)));
        targets.retain(|target| elsewhere.iter().all(|given| given.targets.contains(target)));
        Grants {
            grants: powers,
            targets,
        }
    }
}

impl Computers {
    pub(crate) fn of(&self, key: &[u8]) -> Option<&Computer> {
        self.mine.iter().find(|computer| computer.key == key)
    }

    pub(crate) fn asks(&self, key: &[u8]) -> Option<&Asking> {
        self.asking.iter().find(|node| node.key == key)
    }

    pub(crate) fn holds(&self, key: &[u8]) -> bool {
        self.of(key).is_some() || self.asks(key).is_some()
    }
}

impl Computer {
    pub(crate) fn on(&self) -> impl Iterator<Item = &Does> {
        self.does.iter().filter(|does| does.is_on())
    }

    pub(crate) fn does(&self, program: &str) -> Option<&Does> {
        self.does.iter().find(|does| does.program == program)
    }

    pub(crate) fn unlogged(&self) -> Vec<&Does> {
        let Some(logs) = self.logs.as_ref().filter(|logs| logs.answers) else {
            return Vec::new();
        };
        let is_kept = |does: &&Does| logs.programs.contains(&does.program);
        self.on().filter(|does| !is_kept(does)).collect()
    }

    /// The programs that answer everyone and get no work that names no computer.
    fn answers_unsent(&self) -> Vec<String> {
        self.unsent_with(|slot| slot.answers == Answers::Everyone)
    }

    /// Those that would, were the whole computer open to everyone.
    fn unsent_once_open(&self) -> Vec<String> {
        self.unsent_with(|_| true)
    }

    fn unsent_with(&self, answers: impl Fn(&Slot) -> bool) -> Vec<String> {
        let unsent = self.does.iter().filter(|does| {
            let slot = does.slot().filter(|slot| slot.is_reserved);
            does.works_for != WorksFor::Unasked && slot.is_some_and(&answers)
        });
        unsent.map(|does| does.program.clone()).collect()
    }
}

impl Able {
    /// A program runs without the part a computer cannot do.
    pub(crate) fn is_enough(&self) -> bool {
        !matches!(self, Able::No { .. })
    }
}

impl Does {
    fn of(row: halo_contract::Does, running: &Running, at: At, terms: Option<Terms>) -> Self {
        let (given, unlet) = (at.opened(given_there(&row)), &running.unlet.needs);
        let placing = row.gives.0.as_ref().and_then(Open::read);
        let placing = placing.unwrap_or_else(|| given::powers(&row.placing.0));
        let placing = with(placing, &at.opened(unlet.clone()));
        let unasked = given::beyond(&given, unlet);
        let waits = given::beyond(&unasked, unlet);
        let asks = Asks {
            gives: given::beyond(&given, &placing),
            for_the_vote: running.unlet.for_the_vote(at.key, unasked),
        };
        let fails = row
            .stands
            .as_ref()
            .and_then(|stands| stands.unrunnable.clone());
        let stands = match &row.stands {
            Some(stands) => {
                let answers = |callers| Answers::of(callers, Some(at.owner), stands.for_its_owner);
                let Terms {
                    labels, reserved, ..
                } = terms.unwrap_or_default();
                Stands::On(Slot {
                    id: stands.id,
                    answers: answers(stands.callers.as_deref()),
                    listed: answers(row.listed.0.as_deref()),
                    labels,
                    is_reserved: reserved,
                    fails,
                })
            }
            None => Stands::Off,
        };
        Self {
            title: running.title().to_owned(),
            says: running.says(),
            works_for: running.works_for(),
            able: able(&row.lacks, at.can),
            stands,
            placing,
            asks,
            is_kept_back: row.is_kept_back.0,
            program: row.program,
            given,
            waits,
        }
    }

    pub(crate) fn is_on(&self) -> bool {
        matches!(self.stands, Stands::On(_))
    }

    pub(crate) fn slot(&self) -> Option<&Slot> {
        match &self.stands {
            Stands::On(slot) => Some(slot),
            Stands::Off => None,
        }
    }

    pub(crate) fn works(&self) -> bool {
        let runs = self.slot().is_some_and(|slot| slot.fails.is_none());
        runs && !self.is_kept_back && self.able.is_enough()
    }

    pub(crate) fn may(&self) -> Given {
        without(self.given.clone(), &self.waits)
    }

    /// The vote that lets it ask for what it needs and the network has yet to let it.
    fn vote_for_what_it_needs(&self) -> Option<Op> {
        let add = self.asks.for_the_vote.clone();
        (add != Grants::default()).then(|| Op::Permit {
            program: self.program.clone(),
            add,
            optional: Vec::new(),
        })
    }
}

impl Answers {
    /// Whom a slot answers whose terms name `callers`, or everyone. One that halo keeps `for_its_owner` names
    /// them nowhere yet.
    pub(crate) fn of(callers: Option<&[u64]>, owner: Option<u64>, for_its_owner: bool) -> Answers {
        let Some(callers) = callers else {
            return Answers::Everyone;
        };
        let is_owner = |caller: &u64| Some(*caller) == owner;
        let others = callers.iter().copied().filter(|caller| !is_owner(caller));
        Answers::Named {
            others: others.collect(),
            its_owner: for_its_owner || callers.iter().any(is_owner),
        }
    }

    pub(crate) fn others(&self) -> &[u64] {
        match self {
            Answers::Everyone => &[],
            Answers::Named { others, .. } => others,
        }
    }
}

/// A computer as what stands on it is read.
#[derive(Clone, Copy)]
struct At<'a> {
    key: &'a [u8],
    owner: u64,
    can: &'a [Capability],
    holds_each_to_its_own: bool,
}

impl At<'_> {
    /// All that opens there with `given`.
    fn opened(&self, given: Given) -> Given {
        match self.holds_each_to_its_own {
            true => given,
            false => with_all_that_opens(given),
        }
    }
}

/// What its owner gave a program there: its powers alone while halo notes the rest.
fn given_there(does: &halo_contract::Does) -> Given {
    let given = does.given.0.as_ref().and_then(Open::read);
    given.unwrap_or_else(|| given::powers(&does.may.0))
}

pub(crate) async fn computers(host: Host, reader: Reader) -> Result<Computers, Error> {
    let Some(account) = reader.account else {
        return Ok(Computers::default());
    };
    let owned = computers_view::computers(&host, account);
    let asking = pages(|after| {
        let page = host.query(ask::Asking {
            account,
            after,
            limit: None,
        });
        async move { page.await.map(|(_, nodes, next)| (nodes, next)) }
    });
    let (mine, asking) = futures::try_join!(owned, asking)?;
    let asking = asking.iter().filter_map(|asking| asking.read()).collect();
    if mine.is_empty() {
        return Ok(Computers {
            asking,
            ..Computers::default()
        });
    }
    let running = running(&host).await?;
    let read = mine
        .into_iter()
        .map(|listed| computer(&host, account, listed, &running));
    let others = running.iter().filter(|running| !running.has_switch());
    let others = others.map(|running| at_work(&host, running));
    let says = Says::read(&host, &reader);
    let (mut mine, others, says) =
        futures::try_join!(try_join_all(read), try_join_all(others), says)?;
    unsent(&host, account, &mut mine).await?;
    Ok(Computers {
        mine,
        asking,
        others,
        says,
    })
}

/// What of the work that names no computer the network has yet to send to each, with the vote on it.
async fn unsent(host: &Host, reader: u64, mine: &mut [Computer]) -> Result<(), Error> {
    let each = mine.iter().map(Computer::answers_unsent);
    let each: Vec<Vec<String>> = each.collect();
    if each.iter().all(Vec::is_empty) {
        return Ok(());
    }
    let open = vote_view::open::read(host, Some(reader)).await?;
    for (computer, programs) in mine.iter_mut().zip(each) {
        if programs.is_empty() {
            continue;
        }
        let sent: Vec<_> = (send_work(&computer.key, &programs).iter())
            .map(motion)
            .collect();
        let mut votes = open.votes.iter();
        let vote = votes.find(|vote| vote.motions().iter().any(|motion| sent.contains(motion)));
        computer.unsent = Some(Unsent {
            programs,
            vote: vote.map(|vote| (vote.clone(), open.needed)),
        });
    }
    Ok(())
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

/// Those with a switch as halo lists them, and the others by title.
async fn running(host: &Host) -> Result<Vec<Running>, Error> {
    let rows = pages(|after| {
        let page = host.query(ask::GrantsOf { after, limit: None });
        async move { page.await.map(|(_, rows, next)| (rows, next)) }
    });
    let roster = host.query(programs_role::ask::Roster);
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
        let needs = stated.as_ref().and_then(|stated| stated.halo.clone());
        let needs = needs.map_or_else(Grants::default, |halo| Grants {
            grants: halo.grants,
            targets: halo.targets,
        });
        let unlet = Unlet::read(host, &row.program, &row.grants, needs).await?;
        let runs_on_none = stated.as_ref().is_some_and(|stated| stated.halo.is_none());
        let words = stated.and_then(|stated| stated.on_a_computer);
        let is_left_out = words.is_none() && runs_on_none;
        Ok::<_, Error>((!is_left_out).then_some(Running {
            program: row.program,
            words,
            unlet,
        }))
    });
    let read = try_join_all(read).await?.into_iter().flatten();
    let (mut switched, mut others): (Vec<_>, Vec<_>) = read.partition(Running::has_switch);
    others.sort_by_cached_key(|other: &Running| other.title().to_lowercase());
    switched.extend(others);
    Ok(switched)
}

/// What of `asked` neither `held`, the program's grants row, nor what its owners may add to it lets it ask
/// for. A power this page is too old to name is left out: Software says so.
async fn unlet(host: &Host, program: &str, held: &Grants, asked: Grants) -> Result<Given, Error> {
    let all = |grants: Grants| Given {
        powers: grants.grants,
        targets: grants.targets,
        ..Given::default()
    };
    let mut new = given::beyond(&all(held.clone()), &all(asked));
    new.powers
        .retain(|power| !matches!(power, Capability::Other(_)));
    if new.powers.is_empty() {
        return Ok(new);
    }
    let program = program.to_owned();
    let offered = host.query(ask::Optional { program }).await?;
    new.powers.retain(|power| !offered.contains(power));
    Ok(new)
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

async fn at_work(host: &Host, running: &Running) -> Result<AtWork, Error> {
    let on = slots_of(host, &running.program).await?.len();
    Ok(AtWork {
        program: running.program.clone(),
        title: running.title().to_owned(),
        says: running.says(),
        on,
    })
}

pub(crate) async fn does_there(
    host: &Host,
    node: &[u8],
    program: &str,
) -> Result<Option<halo_contract::Does>, Error> {
    let asked = ask::DoesThere {
        node: node.to_vec(),
        program: program.to_owned(),
    };
    Ok(host.query(asked).await?.and_then(|there| there.read()))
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
    listed: halo_contract::Computer,
    running: &[Running],
) -> Result<Computer, Error> {
    let key = listed.key.clone();
    let writes = host.query(ask::Writes { key: key.clone() });
    let can = host.query(ask::Machine { key: key.clone() });
    let logs = host.query(ask::Logs { node: key.clone() });
    let (mut rows, writes, can, logs) = futures::try_join!(does_on(host, &key), writes, can, logs)?;
    let (lent, can) = (listed.lent.read(), can.unwrap_or_default());
    let at = At {
        key: &key,
        owner,
        can: &can,
        holds_each_to_its_own: listed.holds_each_to_its_own(),
    };
    let does = running.iter().filter_map(|running| {
        let row = rows.iter().position(|row| row.program == running.program)?;
        Some((rows.swap_remove(row), running))
    });
    let does: Vec<_> = does.collect();
    let does = does.into_iter().map(|(row, running)| async move {
        let terms = match &row.stands {
            Some(stands) => host.query(ask::Terms { id: stands.id }).await?,
            None => None,
        };
        Ok::<_, Error>(Does::of(row, running, at, terms))
    });
    let does = try_join_all(does).await?;
    Ok(Computer {
        node: listed.beside,
        since: listed.since,
        is_open: lent.as_ref().is_some_and(|lent| lent.anyone.0),
        does,
        unsent: None,
        limits: lent.as_ref().map(Limits::from).unwrap_or_default(),
        logs: logs.and_then(|logs| logs.read()),
        unheard: writes.and_then(|writes| writes.why),
        key,
    })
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
        (false, _) => {
            let unsaid = none.iter().filter(|(_, why)| why.is_none());
            Able::No {
                unsaid: unsaid.map(|(grant, _)| *grant).collect(),
                whys: whys(none),
            }
        }
        (true, false) => Able::Partly(whys(partly)),
        (true, true) => Able::Yes,
    }
}

async fn sent(host: &Host, op: Op) -> Result<(), Undone> {
    super::kept(&host.ask::<Submit<Halo>>(op).await)
}

/// Its owner puts `program` on that computer, or lets one that stands there do more or answer more.
pub(crate) fn place(node: &[u8], program: &str, gives: &Given, callers: Callers) -> Op {
    Op::PlaceWithin {
        node: node.to_vec(),
        program: program.to_owned(),
        gives: Open::of(gives),
        callers,
    }
}

/// A program as it is put on a computer.
pub(crate) struct Put<'a> {
    pub(crate) node: &'a [u8],
    pub(crate) program: &'a str,
    pub(crate) gives: &'a Given,
    pub(crate) works_for: WorksFor,
    /// Its owner opened the computer to everyone.
    pub(crate) is_open: bool,
}

impl Put<'_> {
    /// Its owner's placement, for themselves at first, or for everyone where the network alone has work for the
    /// program. And what the network is asked for, where its work that names no computer is to come here.
    pub(crate) fn ops(&self) -> (Op, Vec<Op>) {
        let (callers, is_sent_work) = match self.works_for {
            WorksFor::Named => (Callers::Named(Vec::new()), self.is_open),
            WorksFor::Network => (Callers::Everyone, true),
            WorksFor::Unasked => (Callers::Named(Vec::new()), false),
        };
        let work = match is_sent_work {
            true => send_work(self.node, &[self.program.to_owned()]),
            false => Vec::new(),
        };
        (place(self.node, self.program, self.gives, callers), work)
    }
}

/// Switches `does` on, with what the network has to agree to beside it. It reads nothing first: the press that
/// asked for it lets the app ask its person for a few seconds only.
pub(crate) async fn switch_on(
    host: Host,
    computer: Computer,
    does: Does,
    says: Says,
) -> Result<(), Undone> {
    let put = Put {
        node: &computer.key,
        program: &does.program,
        gives: &does.placing,
        works_for: does.works_for,
        is_open: computer.is_open,
    };
    let (place, work) = put.ops();
    let vote = says.of(does.vote_for_what_it_needs(), work);
    in_one_act(&host, vec![place], vote).await
}

pub(crate) async fn switch_off(host: Host, slot: PlacementId) -> Result<(), Undone> {
    sent(&host, Op::Unplace { id: slot }).await
}

/// The owner lets `does` do what it asks for beside what it does there.
pub(crate) async fn lets(host: Host, node: Vec<u8>, does: Does, says: Says) -> Result<(), Undone> {
    let all = with(does.given.clone(), &does.asks.gives);
    let place = place(&node, &does.program, &all, Callers::Named(Vec::new()));
    let vote = says.of(does.vote_for_what_it_needs(), Vec::new());
    in_one_act(&host, vec![place], vote).await
}

/// Opens the whole computer to everyone in the network, which is asked in the same act to send it the work that
/// names no computer too, or closes it again.
pub(crate) async fn open_to_everyone(
    host: Host,
    computer: Computer,
    open: bool,
    says: Says,
) -> Result<(), Undone> {
    let node = computer.key.clone();
    let opens = Op::OpenMachine { node, open };
    let work = match open {
        true => send_work(&computer.key, &computer.unsent_once_open()),
        false => Vec::new(),
    };
    in_one_act(&host, vec![opens], says.of(None, work)).await
}

/// Asks the network alone, for what answers everyone there already.
pub(crate) async fn ask_for_work(
    host: Host,
    node: Vec<u8>,
    programs: Vec<String>,
    says: Says,
) -> Result<(), Undone> {
    let vote = says.of(None, send_work(&node, &programs));
    in_one_act(&host, Vec::new(), vote).await
}

/// Has a program on a computer of `owner`'s answer whom `then` says by their own list, and nobody else.
pub(crate) async fn answer(
    host: Host,
    owner: u64,
    node: Vec<u8>,
    does: Does,
    then: Answers,
    says: Says,
) -> Result<(), Undone> {
    let Some(slot) = does.slot() else {
        return Ok(());
    };
    let lets_in = |callers| place(&node, &does.program, &does.given, callers);
    let (its_owners, work) = match (&slot.listed, then) {
        (Answers::Everyone, Answers::Everyone) => return Ok(()),
        (_, Answers::Everyone) => {
            let work = match slot.is_reserved {
                true => send_work(&node, std::slice::from_ref(&does.program)),
                false => Vec::new(),
            };
            (vec![lets_in(Callers::Everyone)], work)
        }
        (Answers::Everyone, Answers::Named { others, .. }) => {
            let named = Op::Terms {
                id: slot.id,
                terms: Some(Terms {
                    labels: slot.labels.clone(),
                    reserved: slot.is_reserved,
                    callers: Some([vec![owner], others].concat()),
                }),
            };
            (vec![named], Vec::new())
        }
        (Answers::Named { others: now, .. }, Answers::Named { others: then, .. }) => {
            let (added, removed) = (beyond(&then, now), beyond(now, &then));
            let adds = (!added.is_empty()).then(|| lets_in(Callers::Named(added)));
            let removes = (!removed.is_empty()).then(|| Op::ChangeTerms {
                id: slot.id,
                add_labels: Vec::new(),
                remove_labels: Vec::new(),
                reserved: None,
                add_callers: Vec::new(),
                remove_callers: removed,
            });
            (adds.into_iter().chain(removes).collect(), Vec::new())
        }
    };
    in_one_act(&host, its_owners, says.of(None, work)).await
}

fn beyond(these: &[u64], those: &[u64]) -> Vec<u64> {
    let each = these.iter().copied();
    each.filter(|account| !those.contains(account)).collect()
}

/// Lets the network use `to` of the computer, whole: a kind left out has no limit.
pub(crate) async fn limit_use(host: Host, node: Vec<u8>, to: Share) -> Result<(), Undone> {
    let to = Open::of(&to);
    sent(&host, Op::LimitUse { node, to }).await
}

pub(crate) async fn keep_logs(host: Host, computer: Computer) -> Result<(), Undone> {
    let again = computer.unlogged().into_iter().map(|does| {
        let nobody_new = Callers::Named(Vec::new());
        place(&computer.key, &does.program, &does.given, nobody_new)
    });
    in_one_act(&host, again.collect(), None).await
}

pub(crate) async fn answer_log(
    host: Host,
    node: Vec<u8>,
    ask: u64,
    lets: Option<halo_contract::LogSeen>,
) -> Result<(), Undone> {
    sent(&host, Op::AnswerLogAsk { node, ask, lets }).await
}

pub(crate) async fn read_no_more(host: Host, node: Vec<u8>, account: u64) -> Result<(), Undone> {
    let readers = Op::ChangeLogReaders {
        node,
        add: Vec::new(),
        remove: vec![account],
    };
    sent(&host, readers).await
}

pub(crate) async fn take(host: Host, node: Vec<u8>) -> Result<(), Undone> {
    sent(&host, Op::Claim { node }).await
}

pub(crate) async fn take_out(host: Host, node: Vec<u8>) -> Result<(), Undone> {
    sent(&host, Op::TakeOut { node }).await
}

pub(crate) async fn turn_away(host: Host, node: Vec<u8>) -> Result<(), Undone> {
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
