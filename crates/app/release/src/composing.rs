//! What of the releases that wait fits, judged as the one update they make: each beside the code the
//! others bring, over what will run where their changes land. What does not fit is left out with all
//! that needs it, and waits.
use std::collections::{BTreeMap, BTreeSet};

use ::program::schema::judge;
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx, code, unexpected_reply};
use halo_contract::{Capability, Grants};
use programs_contract::{Change, Standing, Step};
use release_protocol::{Code, Platform as Released, What};
use updating::Update;
use valset_contract::protocol::{Binary, Platform};
use valset_contract::{CoreUpdate, Later, WebUpdate};

use crate::Arrival;
use crate::codes::Codes;
use crate::newer_rules::{ask_to_begin, waits_for_rules};
use crate::rules::{
    change_by_vote, change_of, comes_after, held_under, in_force, may_be_older, met, of_valset,
    origin_of, served_web, standing_of, takes_seats_alone, was_undone, where_a_set_lands,
};
use crate::state::HELD_FOR;

/// A program or view whose release fits by itself, and how it meets each program it calls.
struct Proposed {
    arrival: u64,
    change: Change,
    over: BlobId,
    met: Vec<Met>,
}

/// A release judged by itself, before it is held against what the others bring.
enum Alone {
    Fits(Proposed),
    /// Newer rules are all it waits for.
    NeedsNewerRules,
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
    fn is_fit_beside(&self, stays: &BTreeSet<ProgramId>) -> bool {
        let is_replaced = self
            .callee
            .as_ref()
            .is_some_and(|name| stays.contains(name));
        match &self.then {
            Some(then) if is_replaced => then.is_none(),
            _ => self.now.is_none(),
        }
    }

    fn fits_only_then(&self) -> bool {
        self.now.is_some() & matches!(self.then, Some(None))
    }
}

/// The update that waits, and the arrivals it holds.
pub(crate) struct Composed {
    pub(crate) update: Update,
    pub(crate) holds: BTreeSet<u64>,
}

pub(crate) fn composed(ctx: &ExecCtx, waiting: &[Arrival]) -> Result<Composed, Error> {
    let codes = &Codes::of(ctx);
    let mut update = Update::default();
    let mut holds = BTreeSet::new();
    let mut proposed = BTreeMap::new();
    let mut need_newer_rules = Vec::new();
    for arrived in waiting {
        match &arrived.released.what {
            What::Core {
                protocol,
                platforms,
            } => {
                update.core = core(ctx, *protocol, platforms)?;
                holds.extend(update.core.as_ref().map(|_| arrived.n));
            }
            What::Web { code } => {
                holds.insert(arrived.n);
                update.web = Some(WebUpdate {
                    previous: served_web(ctx)?,
                    archive: code.blob,
                });
            }
            what @ (What::Program { .. } | What::View { .. }) => {
                if waits_for_newer_programs(codes, what)? {
                    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
                    HELD_FOR.insert(ctx, &(programs, arrived.n));
                    continue;
                }
                match proposes(codes, arrived, change_by_vote)? {
                    Alone::Fits(one) => {
                        proposed.insert(one.change.program().to_owned(), one);
                    }
                    Alone::NeedsNewerRules => need_newer_rules.push(arrived),
                    Alone::StaysOut => {}
                }
            }
        }
    }
    ask_to_begin(ctx, codes, &need_newer_rules)?;
    let brought = meet_beside_each_other(codes, &mut proposed)?;
    let stays = staying(&proposed);
    for (name, proposed) in proposed {
        if !stays.contains(&name) {
            waits_for_its_callees(ctx, &proposed);
            continue;
        }
        if let Some(code) = brought.codes.get(&name) {
            let powers = powers(codes, &name, *code)?;
            if !powers.is_empty() {
                update.powers.insert(name.clone(), powers);
            }
        }
        holds.insert(proposed.arrival);
        update.programs.insert(name, step(codes, proposed)?);
    }
    Ok(Composed { update, holds })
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
            proposed.met = met(codes, code, &brought)?;
        }
    }
    Ok(brought)
}

/// `arrived` and the releases held here that fit once all of them run, though by itself none does:
/// nothing where it does not fit beside them either.
pub(crate) fn fit_only_together(
    codes: &Codes<'_>,
    arrived: &Arrival,
) -> Result<Vec<(Arrival, Step)>, Error> {
    let mut arrivals = BTreeMap::new();
    let mut proposed = BTreeMap::new();
    let mut next = vec![arrived.clone()];
    while let Some(arrived) = next.pop() {
        let Alone::Fits(one) = proposes(codes, &arrived, change_of)? else {
            continue;
        };
        let name = one.change.program().to_owned();
        if proposed.contains_key(&name) {
            continue;
        }
        if let Some(code) = one.change.code() {
            let met = met(codes, code, &Beside::default())?.into_iter();
            for callee in met.filter_map(|met| met.now.and(met.callee)) {
                next.extend(held_under(codes, &callee)?);
            }
        }
        proposed.insert(name.clone(), one);
        arrivals.insert(arrived.n, arrived);
    }
    meet_beside_each_other(codes, &mut proposed)?;
    let stays = staying(&proposed);
    proposed.retain(|name, _| stays.contains(name));
    let is_among_them = proposed.values().any(|one| one.arrival == arrived.n);
    if !is_among_them {
        return Ok(Vec::new());
    }
    let mut together = Vec::new();
    for one in proposed.into_values() {
        if let Some(arrived) = arrivals.remove(&one.arrival) {
            together.push((arrived, step(codes, one)?));
        }
    }
    Ok(together)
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

type ChangeOf = fn(&Codes<'_>, Option<&Standing>, &What) -> Option<(Change, BlobId)>;

/// The change a release makes (`change_of`), unless something about it alone keeps it out of what is
/// asked for: it may be older than what runs, was undone here, breaks what its callers were built
/// against, needs newer rules, or is not the network's to put on without a person choosing it.
fn proposes(codes: &Codes<'_>, arrived: &Arrival, change_of: ChangeOf) -> Result<Alone, Error> {
    let ctx = codes.ctx;
    let what = &arrived.released.what;
    let standing = standing_of(ctx, what, where_a_set_lands(ctx))?;
    let Some((change, over)) = change_of(codes, standing.as_ref(), what) else {
        return Ok(Alone::StaysOut);
    };
    let origin = origin_of(ctx, arrived.link, over)?;
    let may_be_older = origin.is_none_or(|origin| may_be_older(arrived, origin).is_some());
    let was_undone = was_undone(ctx, what, standing.as_ref())?.is_some();
    let breaks = match what {
        What::Program { code, .. } => codes.breaks(over, code.blob).is_some(),
        _ => false,
    };
    if may_be_older | was_undone | breaks {
        return Ok(Alone::StaysOut);
    }
    if waits_for_rules(codes, what)?.is_some() {
        return Ok(Alone::NeedsNewerRules);
    }
    Ok(Alone::Fits(Proposed {
        arrival: arrived.n,
        change,
        over,
        met: Vec::new(),
    }))
}

/// The programs whose changes fit once every one that does not is left out.
fn staying(proposed: &BTreeMap<ProgramId, Proposed>) -> BTreeSet<ProgramId> {
    let mut stays: BTreeSet<ProgramId> = proposed.keys().cloned().collect();
    loop {
        let does_not_fit = proposed.iter().find(|(name, proposed)| {
            let mut met = proposed.met.iter();
            stays.contains(*name) && !met.all(|met| met.is_fit_beside(&stays))
        });
        let Some((name, _)) = does_not_fit else {
            return stays;
        };
        stays.remove(name);
    }
}

fn waits_for_its_callees(ctx: &ExecCtx, proposed: &Proposed) {
    let unmet = proposed.met.iter().filter(|met| met.now.is_some());
    for callee in unmet.filter_map(|met| met.callee.clone()) {
        HELD_FOR.insert(ctx, &(callee, proposed.arrival));
    }
}

fn step(codes: &Codes<'_>, proposed: Proposed) -> Result<Step, Error> {
    let Proposed {
        change, over, met, ..
    } = proposed;
    let of_this_update = met.iter().filter(|met| met.fits_only_then());
    let mut after: BTreeSet<ProgramId> = of_this_update
        .filter_map(|met| met.callee.clone())
        .collect();
    if let Some(code) = change.code() {
        after.extend(comes_after(codes, code)?);
    }
    Ok(Step {
        change,
        expected: Some(over),
        after: after.into_iter().collect(),
    })
}

/// The ops that let new code do on nodes what it states and its program may not do there yet. None
/// where one of them says something nobody here can put in words, nor where they wait for the owners of
/// the computers that may run the program already: theirs is a yes apart from any update.
fn powers(codes: &Codes<'_>, name: &str, code: BlobId) -> Result<Vec<halo_contract::Op>, Error> {
    let ctx = codes.ctx;
    let stated = codes.needs(code).ok().flatten().unwrap_or_default();
    let has_switch = stated.on_a_computer.is_some_and(|does| does.has_switch);
    let env = ctx.env();
    let (Some(needs), Ok(halo)) = (stated.halo, env.role(abi::role::HALO)) else {
        return Ok(Vec::new());
    };
    let (row, optional) = kept(ctx, halo, name)?;
    let mut lacking = halo_contract::lacking(name, needs, row.clone(), Some(optional));
    if halo_contract::waits_for_owners(row.as_ref(), &lacking) {
        return Ok(Vec::new());
    }
    let ruled = ruled_of_owners(ctx, halo, name)?;
    lacking.extend(halo_contract::unsaid_of_owners(name, has_switch, ruled));
    let all_said = lacking.iter().all(|op| halo_contract::allows(op).is_some());
    Ok(match all_said {
        true => lacking,
        false => Vec::new(),
    })
}

fn ruled_of_owners(
    ctx: &QueryCtx,
    halo: &ProgramId,
    name: &str,
) -> Result<Option<Option<bool>>, Error> {
    use halo_contract::{Query, Reply};
    let program = name.to_owned();
    match ctx.query(halo.clone(), &Query::ForOwners { program }) {
        Ok(Reply::ForOwners(starts)) => Ok(Some(starts)),
        Ok(other) => Err(unexpected_reply(halo, "ForOwners", &other)),
        Err(refused) if refused.code == code::INVALID_INPUT => Ok(None),
        Err(refused) => Err(refused),
    }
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
