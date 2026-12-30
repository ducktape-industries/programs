//! What of the releases that wait fits, judged as the update they make: each beside the code the others
//! bring, over what will run where their changes land. What may be older than what runs is an update of
//! its own, what only a person can choose is held back, and the rest waits with all that needs it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::schema::judge;
use ::program::{BlobId, Error, ProgramId, QueryCtx, Roles, unexpected_reply};
use halo_contract::{Capability, Grants};
use programs_contract::{Change, Standing, Step, the_votes_alone};
use release_protocol::{Code, Platform as Released, What};
use updating::Update;
use valset_contract::protocol::{Binary, Platform};
use valset_contract::{CoreUpdate, Later, WebUpdate};

use crate::codes::Codes;
use crate::newer_rules::{Needed, newest_needed, waits_for_rules};
use crate::rules::{
    arrival, change_by_vote, code_under, comes_after, has_yet_to_go_in, held_under, in_force,
    is_releases_to_set, may_be_older, met, new_here, newest_under, of_valset, origin_of,
    served_web, standing_of, takes_on, takes_seats_alone, was_undone, where_a_set_lands,
};
use crate::state::{COMES_WITH, LATEST};
use crate::{Arrival, State, along, coming, core_here};

/// A program or view whose release fits by itself, and how it meets each program it calls. One new here
/// stands over its own code.
struct Proposed {
    arrival: u64,
    change: Change,
    over: BlobId,
    met: Vec<Met>,
    may_be_older: Option<judge::Reason>,
    comes_with: Option<ComesWith>,
}

/// The program whose new code brings one that is new here, and whether release Sets that code itself as
/// soon as the new one runs.
struct ComesWith {
    program: ProgramId,
    goes_in_itself: bool,
}

/// A release judged by itself, before it is held against what the others bring.
enum Alone {
    Fits(Proposed),
    /// Newer rules are all it waits for.
    NeedsNewerRules,
    /// Nothing that comes beside it makes it fit, so it is held for review.
    IsAPersons(State),
    StaysOut,
}

/// What an update puts in at the same time: the new code of programs, and which of them comes to fill
/// each role nobody fills yet.
#[derive(Default)]
pub(crate) struct Beside {
    pub(crate) codes: BTreeMap<ProgramId, BlobId>,
    pub(crate) seats: BTreeMap<String, ProgramId>,
}

/// How new code meets a program it calls: by the code that runs, and by the code this update would
/// put in its place, where it brings some. The callee is the role it is called by where no program fills
/// that, now or by this update.
pub(crate) struct Met {
    pub(crate) callee: Option<ProgramId>,
    pub(crate) now: Option<judge::Reason>,
    pub(crate) ends_with_an_update: bool,
    pub(crate) then: Option<Option<judge::Reason>>,
}

impl Met {
    fn is_fit_beside(&self, programs: &BTreeSet<ProgramId>) -> bool {
        let is_replaced = self
            .callee
            .as_ref()
            .is_some_and(|name| programs.contains(name));
        match &self.then {
            Some(then) if is_replaced => then.is_none(),
            _ => self.now.is_none(),
        }
    }

    fn fits_only_then(&self) -> bool {
        self.now.is_some() & matches!(self.then, Some(None))
    }

    /// Whether what it lacks is due, `comes_later` being what releases that wait here bring.
    fn is_yet_to_come(&self, comes_later: &BTreeSet<String>) -> bool {
        let is_brought = self
            .callee
            .as_ref()
            .is_some_and(|callee| comes_later.contains(callee));
        self.ends_with_an_update | self.fits_only_then() | is_brought
    }
}

/// What the note of a vote opens with where something in it may be older than what runs.
const MAY_BE_OLDER: &str = "This may be older than what runs here, so it is asked for apart from the rest. Older code may not read what newer code has kept, and what this network changed for itself would be gone.";

/// An update to have the validators asked for, the arrivals it holds, each with the code whose place it
/// takes, and which of its programs may be older than what runs, by why.
#[derive(Default)]
pub(crate) struct Asks {
    pub(crate) update: Update,
    pub(crate) holds: BTreeMap<u64, Option<BlobId>>,
    may_be_older: BTreeMap<String, Vec<ProgramId>>,
}

impl Asks {
    /// What whoever votes has to weigh first, then `says`, what its publisher said of it.
    pub(crate) fn note(&self, says: &str) -> String {
        let warns = (!self.may_be_older.is_empty()).then(|| MAY_BE_OLDER.to_owned());
        let doubts = self.may_be_older.iter();
        let doubts = doubts.map(|(why, programs)| format!("{}: {why}", programs.join(", ")));
        let says = (!says.is_empty()).then(|| says.to_owned());
        let lines: Vec<String> = warns.into_iter().chain(doubts).chain(says).collect();
        self.update.note(&lines.join("\n"))
    }

    pub(crate) fn holds_what_automatic_puts_in(&self, roles: &Roles) -> bool {
        let is_known_newer = self.may_be_older.is_empty();
        let mut steps = self.update.programs.values();
        is_known_newer
            && steps.any(|step| match &step.change {
                Change::Set(entry) => !the_votes_alone(roles, &entry.program),
                Change::SetView(_) => true,
                _ => false,
            })
    }
}

/// What becomes of the releases that wait: what is asked for, and in a vote of its own what may be older
/// than what runs with all that needs it, so that nobody declines the one for the other; and how each
/// that only a person can choose stands. Then what each of the rest waits for, by the arrival: the newest
/// rules any of them needs, and the programs and roles whose change has them judged again.
pub(crate) struct Composed {
    pub(crate) known_newer: Asks,
    pub(crate) maybe_older: Asks,
    pub(crate) held_back: BTreeMap<u64, State>,
    pub(crate) needs_rules: Option<Needed>,
    pub(crate) held_for: BTreeSet<(ProgramId, u64)>,
}

pub(crate) fn composed(codes: &Codes<'_>, waiting: &[Arrival]) -> Result<Composed, Error> {
    let ctx = codes.ctx;
    let mut held_for = BTreeSet::new();
    let mut known_newer = Asks::default();
    let mut maybe_older = Asks::default();
    let mut held_back = BTreeMap::new();
    let mut proposed = BTreeMap::new();
    let mut need_newer_rules = Vec::new();
    for arrived in waiting {
        match &arrived.released.what {
            What::Core {
                protocol,
                platforms,
            } => {
                if let Some(review) = may_be_an_older_core(ctx, arrived, *protocol)? {
                    held_back.insert(arrived.n, review);
                    continue;
                }
                let core = core(ctx, *protocol, platforms)?;
                known_newer
                    .holds
                    .extend(core.as_ref().map(|_| (arrived.n, None)));
                known_newer.update.core = core;
            }
            What::Web { code } => {
                let previous = served_web(ctx)?;
                known_newer.holds.insert(arrived.n, previous);
                known_newer.update.web = Some(WebUpdate {
                    previous,
                    archive: code.blob,
                });
            }
            what @ (What::Program { .. } | What::View { .. }) => {
                if waits_for_newer_programs(codes, what)? {
                    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
                    held_for.insert((programs, arrived.n));
                    continue;
                }
                match proposes(codes, arrived)? {
                    Alone::Fits(one) => {
                        proposed.insert(one.change.program().to_owned(), one);
                    }
                    Alone::NeedsNewerRules => need_newer_rules.push(arrived),
                    Alone::IsAPersons(review) => {
                        held_back.insert(arrived.n, review);
                        let end_it = brings(codes, arrived)?.into_iter();
                        held_for.extend(end_it.map(|ends_it| (ends_it, arrived.n)));
                    }
                    Alone::StaysOut => {}
                }
            }
        }
    }
    let needs_rules = newest_needed(codes, &need_newer_rules);
    let brought = meet_beside_each_other(codes, &mut proposed)?;
    let known = proposed
        .iter()
        .filter(|(_, one)| one.may_be_older.is_none());
    let known = known.map(|(name, _)| name.clone()).collect();
    let known = staying(&proposed, known, &BTreeSet::new());
    let others = proposed.keys().filter(|name| !known.contains(*name));
    let others = staying(&proposed, others.cloned().collect(), &known);
    let mut unfit = Vec::new();
    for (name, proposed) in proposed {
        let asks = match (known.contains(&name), others.contains(&name)) {
            (true, _) => &mut known_newer,
            (false, true) => &mut maybe_older,
            (false, false) => {
                held_for.extend(waits_for_its_callees(&proposed));
                unfit.push(proposed);
                continue;
            }
        };
        if let Some(code) = brought.codes.get(&name) {
            let powers = powers(codes, &name, *code)?;
            if !powers.is_empty() {
                asks.update.powers.insert(name.clone(), powers);
            }
        }
        if let Some(why) = &proposed.may_be_older {
            let same = asks.may_be_older.entry(why.to_string()).or_default();
            same.push(name.clone());
        }
        if let Some(ComesWith { program: with, .. }) = &proposed.comes_with {
            let split_off = along::held_as(ctx, &name, with.clone())?;
            asks.update.split_off.insert(name.clone(), split_off);
        }
        let arrival = proposed.arrival;
        let step = step(codes, proposed)?;
        asks.holds.insert(arrival, step.expected);
        asks.update.programs.insert(name, step);
    }
    if !unfit.is_empty() {
        let comes_later = what_waits_here_brings(codes)?;
        let lacking = unfit.iter().filter_map(|one| {
            let review = lacks_for_good(one, &comes_later)?;
            Some((one.arrival, review))
        });
        held_back.extend(lacking);
    }
    Ok(Composed {
        known_newer,
        maybe_older,
        held_back,
        needs_rules,
        held_for,
    })
}

/// The programs and roles that the newest releases here bring new code for, whatever each waits for.
fn what_waits_here_brings(codes: &Codes<'_>) -> Result<BTreeSet<String>, Error> {
    brought_by(codes, |_| Ok(true))
}

/// As [`what_waits_here_brings`], by those of the releases that `counts` says yes to.
pub(crate) fn brought_by(
    codes: &Codes<'_>,
    counts: impl Fn(&Arrival) -> Result<bool, Error>,
) -> Result<BTreeSet<String>, Error> {
    let mut brought = BTreeSet::new();
    for (_, n) in LATEST.all(codes.ctx)? {
        let arrived = arrival(codes.ctx, n)?;
        let is_a_program = matches!(arrived.released.what, What::Program { .. });
        if is_a_program && has_yet_to_go_in(&arrived) && counts(&arrived)? {
            brought.extend(brings(codes, &arrived)?);
        }
    }
    Ok(brought)
}

/// What a release changes as it is put in, for whoever is held until that changes: the names of the app
/// here, and the roles its code takes on. Nothing where the app neither runs here nor comes along with
/// one that does.
pub(crate) fn brings(codes: &Codes<'_>, arrived: &Arrival) -> Result<Vec<String>, Error> {
    let ctx = codes.ctx;
    let what = &arrived.released.what;
    let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
    let runs = code_under(ctx, what, standing.as_ref())?;
    let goes_in = runs.is_some() || COMES_WITH.has(ctx, &arrived.n);
    let Some(standing) = standing.filter(|_| goes_in) else {
        return Ok(Vec::new());
    };
    let mut brings = standing.names;
    brings.extend(takes_on(codes, what));
    Ok(brings)
}

/// How a release that does not fit stands where something it calls is lacking here and nothing that
/// waits brings it.
fn lacks_for_good(proposed: &Proposed, comes_later: &BTreeSet<String>) -> Option<State> {
    let mut unmet = proposed.met.iter().filter(|met| met.now.is_some());
    let is_for_good = unmet.any(|met| !met.is_yet_to_come(comes_later));
    let lacks = proposed.met.iter().filter_map(|met| met.now.clone());
    let why = proposed.may_be_older.iter().cloned().chain(lacks);
    is_for_good.then(|| review(why, proposed.over))
}

fn review(why: impl Iterator<Item = judge::Reason>, over: BlobId) -> State {
    let why: Vec<String> = why.map(|why| why.to_string()).collect();
    State::Review {
        why: why.join(" "),
        over,
    }
}

/// Each role this release takes on is only a seat, and the programs program that runs here would have
/// people trust it as an office: the vote gives it once a newer one runs.
fn waits_for_newer_programs(codes: &Codes<'_>, what: &What) -> Result<bool, Error> {
    Ok(takes_seats_alone(codes, what) && !codes.programs_tells_seats()?)
}

/// Reads how each of `proposed` meets what it calls beside what the others bring, and answers that.
fn meet_beside_each_other(
    codes: &Codes<'_>,
    proposed: &mut BTreeMap<ProgramId, Proposed>,
) -> Result<Beside, Error> {
    let mut brought = Beside::default();
    for (name, proposed) in proposed.iter() {
        let (entry, roles) = match &proposed.change {
            Change::Set(entry) => (entry, &[][..]),
            Change::Publish { entry, roles } => (entry, roles.as_slice()),
            _ => continue,
        };
        brought.codes.insert(name.clone(), entry.code);
        let seats = roles.iter().map(|role| (role.clone(), name.clone()));
        brought.seats.extend(seats);
    }
    for proposed in proposed.values_mut() {
        if let Some(code) = proposed.change.code() {
            proposed.met = met(codes, (code, proposed.over), &brought)?;
        }
    }
    Ok(brought)
}

/// Whether a release waits for the vote because release may not Set it itself.
fn only_the_vote_sets(codes: &Codes<'_>, arrived: &Arrival) -> Result<bool, Error> {
    Ok(coming::is_waiting(codes.ctx, arrived)? && !is_releases_to_set(codes, arrived)?)
}

/// A release and those that wait here which it fits only beside.
#[derive(Default)]
pub(crate) struct Together {
    /// It and all it needs.
    pub(crate) steps: Vec<(Arrival, Step)>,
    /// It and those that need it in turn, so that none of these can go first; nobody where none does.
    pub(crate) need_each_other: BTreeSet<ProgramId>,
}

/// `arrived` and the releases that wait here which fit once all of them run, though by itself it does
/// not: nothing where it does not fit beside them either.
pub(crate) fn fit_only_together(codes: &Codes<'_>, arrived: &Arrival) -> Result<Together, Error> {
    let mut arrivals = BTreeMap::new();
    let mut proposed = BTreeMap::new();
    let mut next = vec![arrived.clone()];
    while let Some(arrived) = next.pop() {
        let Alone::Fits(one) = proposes(codes, &arrived)? else {
            continue;
        };
        let name = one.change.program().to_owned();
        let waits_for_a_person =
            one.may_be_older.is_some() && !only_the_vote_sets(codes, &arrived)?;
        if waits_for_a_person || proposed.contains_key(&name) {
            continue;
        }
        if let Some(code) = one.change.code() {
            let met = met(codes, (code, one.over), &Beside::default())?.into_iter();
            for callee in met.filter_map(|met| met.now.and(met.callee)) {
                next.extend(held_under(codes, &callee)?);
            }
        }
        proposed.insert(name.clone(), one);
        arrivals.insert(arrived.n, arrived);
    }
    meet_beside_each_other(codes, &mut proposed)?;
    let all = proposed.keys().cloned().collect();
    let stays = staying(&proposed, all, &BTreeSet::new());
    proposed.retain(|name, _| stays.contains(name));
    let its_own = proposed.iter().find(|(_, one)| one.arrival == arrived.n);
    let Some(name) = its_own.map(|(name, _)| name.clone()) else {
        return Ok(Together::default());
    };
    let mut steps = Vec::new();
    for one in proposed.into_values() {
        if let Some(arrived) = arrivals.remove(&one.arrival) {
            steps.push((arrived, step(codes, one)?));
        }
    }
    let needs = steps.iter().map(|(_, step)| {
        let needs = step.after.iter().cloned().collect();
        (step.change.program().to_owned(), needs)
    });
    let mut sets = programs_contract::needing_each_other(&needs.collect()).into_iter();
    let its_set = sets.find(|set| set.contains(&name));
    Ok(Together {
        steps,
        need_each_other: its_set.unwrap_or_default(),
    })
}

/// `together` in an order in which programs takes one after another: whoever fills a role comes before
/// those that ask there by a trait only its new code implements. None where two ask each other so.
pub(crate) fn in_turn(
    codes: &Codes<'_>,
    together: &[(Arrival, Step)],
) -> Option<Vec<(Arrival, Step)>> {
    let mut left: Vec<&(Arrival, Step)> = together.iter().collect();
    let mut in_turn = Vec::new();
    while !left.is_empty() {
        let next = left
            .iter()
            .position(|(_, step)| !asks_what_comes_later(codes, step, &left))?;
        in_turn.push(left.remove(next).clone());
    }
    Some(in_turn)
}

fn asks_what_comes_later(codes: &Codes<'_>, step: &Step, left: &[&(Arrival, Step)]) -> bool {
    let env = codes.ctx.env();
    let code = step.change.code();
    let stated = code.and_then(|code| codes.needs(code).ok().flatten());
    stated.unwrap_or_default().asks.iter().any(|asks| {
        let filled_by = env.roles.get(&asks.of);
        let mut others = left.iter().map(|(_, other)| other);
        let filler = others.find(|other| {
            let program = other.change.program();
            program != step.change.program() && filled_by.is_some_and(|filled| filled == program)
        });
        let runs = filler.and_then(|filler| filler.expected);
        runs.is_some_and(|runs| {
            let speaks = codes.speaks(runs, &asks.of);
            !asks.versions.iter().any(|version| speaks.contains(version))
        })
    })
}

/// How a released core stands that nobody knows to be newer than each one the validators run. It is asked
/// for in no vote: to move to an older one can stop a network.
fn may_be_an_older_core(
    ctx: &QueryCtx,
    arrived: &Arrival,
    protocol: u64,
) -> Result<Option<State>, Error> {
    let runs = core_here::as_new_as(ctx, &arrived.released, protocol)?;
    let mut doubts = Vec::new();
    for commit in &runs.commits {
        let origin = origin_of(ctx, arrived.link, *commit)?;
        doubts.extend(origin.and_then(|origin| may_be_older(arrived, origin)));
    }
    if runs.has_unnamed {
        doubts.push(judge::Reason::says(
            "What runs here doesn't say which commit it was built from, so nobody knows which of the two is newer.",
        ));
    }
    let its_own = arrived.released.known_by();
    let over = runs.commits.into_iter().chain(its_own).next();
    let over = over.filter(|_| !doubts.is_empty());
    Ok(over.map(|over| review(doubts.into_iter(), over)))
}

fn core(
    ctx: &QueryCtx,
    protocol: u64,
    platforms: &[Released],
) -> Result<Option<CoreUpdate>, Error> {
    let goes_back = in_force(ctx)?.is_some_and(|now| protocol < now.version);
    if goes_back {
        return Ok(None);
    }
    let binary = |code: &Code| Binary {
        blob: code.blob,
        len: code.len,
    };
    let platforms = platforms.iter().map(|platform| Platform {
        name: platform.name.clone(),
        node: binary(&platform.node),
        halo: binary(&platform.halo),
    });
    Ok(Some(CoreUpdate {
        previous: of_valset(ctx, valset_contract::ask::Decisions)?,
        platforms: platforms.collect(),
        source: Later(None),
    }))
}

/// The change a release makes, unless something about it alone keeps it out of what is asked for: only
/// a person can choose it, or it needs newer rules.
fn proposes(codes: &Codes<'_>, arrived: &Arrival) -> Result<Alone, Error> {
    let ctx = codes.ctx;
    let what = &arrived.released.what;
    let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
    let standing = standing.as_ref();
    let Some(over) = code_under(ctx, what, standing)? else {
        return comes_along(codes, arrived, standing);
    };
    let Some(origin) = origin_of(ctx, arrived.link, over)? else {
        return Ok(Alone::StaysOut);
    };
    let may_be_older = may_be_older(arrived, origin);
    let for_a_person = why_a_person_chooses(codes, what, standing, over)?;
    if !for_a_person.is_empty() {
        let why = may_be_older.into_iter().chain(for_a_person);
        return Ok(Alone::IsAPersons(review(why, over)));
    }
    let Some((change, over)) = change_by_vote(codes, standing, what) else {
        return Ok(Alone::StaysOut);
    };
    if waits_for_rules(codes, what)?.is_some() {
        return Ok(Alone::NeedsNewerRules);
    }
    Ok(Alone::Fits(Proposed {
        arrival: arrived.n,
        change,
        over,
        met: Vec::new(),
        may_be_older,
        comes_with: None,
    }))
}

/// An app that does not run here goes in only with the update that brings it.
fn comes_along(
    codes: &Codes<'_>,
    arrived: &Arrival,
    standing: Option<&Standing>,
) -> Result<Alone, Error> {
    let ctx = codes.ctx;
    let what = &arrived.released.what;
    let brought_by = COMES_WITH.get(ctx, &arrived.n)?;
    let Some(((change, code), with)) = new_here(codes, what).zip(brought_by) else {
        return Ok(Alone::StaysOut);
    };
    let for_a_person = why_a_person_chooses(codes, what, standing, code)?;
    if !for_a_person.is_empty() {
        return Ok(Alone::IsAPersons(review(for_a_person.into_iter(), code)));
    }
    if waits_for_rules(codes, what)?.is_some() {
        return Ok(Alone::NeedsNewerRules);
    }
    Ok(Alone::Fits(Proposed {
        arrival: arrived.n,
        change,
        over: code,
        met: Vec::new(),
        may_be_older: None,
        comes_with: Some(who_brings_it(codes, &with)?),
    }))
}

fn who_brings_it(codes: &Codes<'_>, with: &str) -> Result<ComesWith, Error> {
    let ctx = codes.ctx;
    let standing = programs_contract::standing_under(ctx, with, where_a_set_lands(ctx))?;
    let runs_as = standing.program.map(|runs| runs.program);
    let mut goes_in_itself = false;
    for arrived in newest_under(ctx, with)? {
        let is_to_go_in = matches!(arrived.state, State::Held | State::Review { .. });
        goes_in_itself |= is_to_go_in
            && !coming::is_waiting(ctx, &arrived)?
            && is_releases_to_set(codes, &arrived)?;
    }
    Ok(ComesWith {
        program: runs_as.unwrap_or_else(|| with.to_owned()),
        goes_in_itself,
    })
}

/// Why nobody is asked to vote a release in unless a person chooses it, whatever comes beside it: it was
/// undone here, breaks what its callers or its own rows were built against, or takes on an office.
fn why_a_person_chooses(
    codes: &Codes<'_>,
    what: &What,
    standing: Option<&Standing>,
    over: BlobId,
) -> Result<Vec<judge::Reason>, Error> {
    let was_undone = was_undone(codes.ctx, what, standing)?;
    let breaks = match what {
        What::Program { code, .. } => codes.breaks(over, code.blob),
        _ => None,
    };
    let offices = match takes_seats_alone(codes, what) {
        true => Vec::new(),
        false => takes_on(codes, what),
    };
    let takes_an_office = (!offices.is_empty()).then(|| {
        judge::Reason::says(format!(
            "It comes to fill {} here, and people would then trust it with more than its own data.",
            offices.join(" and ")
        ))
    });
    let why = was_undone.into_iter().chain(breaks);
    Ok(why.chain(takes_an_office).collect())
}

/// Which of `among` have changes that fit once every one that does not is left out, whether or not
/// `apart`, what another vote brings, runs by then. One new here stays only for what brings it.
fn staying(
    proposed: &BTreeMap<ProgramId, Proposed>,
    among: BTreeSet<ProgramId>,
    apart: &BTreeSet<ProgramId>,
) -> BTreeSet<ProgramId> {
    let mut stays = among;
    loop {
        let with_the_others = &stays | apart;
        let does_not_fit = proposed.iter().find(|(name, proposed)| {
            let mut met = proposed.met.iter();
            let fits = |met: &Met| met.is_fit_beside(&stays) && met.is_fit_beside(&with_the_others);
            let is_brought = proposed
                .comes_with
                .as_ref()
                .is_none_or(|with| with.goes_in_itself || stays.contains(&with.program));
            stays.contains(*name) && !(is_brought && met.all(fits))
        });
        let Some((name, _)) = does_not_fit else {
            return stays;
        };
        stays.remove(name);
    }
}

fn waits_for_its_callees(proposed: &Proposed) -> impl Iterator<Item = (ProgramId, u64)> {
    let unmet = proposed.met.iter().filter(|met| met.now.is_some());
    unmet.filter_map(|met| Some((met.callee.clone()?, proposed.arrival)))
}

fn step(codes: &Codes<'_>, proposed: Proposed) -> Result<Step, Error> {
    let Proposed {
        change,
        over,
        met,
        comes_with,
        ..
    } = proposed;
    let of_this_update = met.iter().filter(|met| met.fits_only_then());
    let mut after: BTreeSet<ProgramId> = of_this_update
        .filter_map(|met| met.callee.clone())
        .collect();
    if let Some(code) = change.code() {
        after.extend(comes_after(codes, (code, over))?);
    }
    Ok(Step {
        change,
        expected: comes_with.is_none().then_some(over),
        after: after.into_iter().collect(),
    })
}

/// The ops that let new code do on nodes what it states and its program may not do there yet. None
/// where one of them says something nobody here can put in words, nor where they wait for the owners of
/// the computers that may run the program already: theirs is a yes apart from any update.
fn powers(codes: &Codes<'_>, name: &str, code: BlobId) -> Result<Vec<halo_contract::Op>, Error> {
    let ctx = codes.ctx;
    let stated = codes.needs(code).ok().flatten().unwrap_or_default();
    let env = ctx.env();
    let (Some(needs), Ok(halo)) = (stated.halo, env.role(abi::role::HALO)) else {
        return Ok(Vec::new());
    };
    let (row, optional) = kept(ctx, halo, name)?;
    let lacking = halo_contract::lacking(name, needs, row.clone(), Some(optional));
    if halo_contract::waits_for_owners(row.as_ref(), &lacking) {
        return Ok(Vec::new());
    }
    let all_said = lacking.iter().all(|op| halo_contract::allows(op).is_some());
    Ok(match all_said {
        true => lacking,
        false => Vec::new(),
    })
}

/// The program's row and what it may have besides, as halo keeps them.
fn kept(
    ctx: &QueryCtx,
    halo: &ProgramId,
    name: &str,
) -> Result<(Option<Grants>, Vec<Capability>), Error> {
    use halo_contract::{Query, Reply};
    let program = name.to_owned();
    let row = match ctx.query(halo.clone(), &Query::Grants { program })? {
        Reply::Grants(row) => row,
        other => return Err(unexpected_reply(halo, "Grants", &other)),
    };
    let program = name.to_owned();
    let optional = match ctx.query(halo.clone(), &Query::Optional { program })? {
        Reply::Optional(optional) => optional,
        other => return Err(unexpected_reply(halo, "Optional", &other)),
    };
    Ok((row, optional))
}
