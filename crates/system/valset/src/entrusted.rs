//! The votes people entrusted to someone, or left to whoever they agreed with ahead. As that someone asks
//! for a motion or votes for it, the votes are cast in a run of valset's own at the end of the block, each
//! by leave of the identity role (`ActAs`), and whoever has still to vote after that is asked as ever. Where the run is
//! refused, everyone is asked. A person's own word stands over what they entrusted: no vote is cast for
//! them for a motion they said no to, nor one that would take back a vote they cast themselves. A vote
//! somebody has sent as a person who agreed ahead is cast by the same rules, and calls for no other.
use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx, Reply, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{Acted, Doing, NamedOp, Op as Identity, agreed_to, entrusted_by};
use scheduler_role::{Op as Scheduler, RunRefused, When};
use store::{Map, Set};

use crate::asked::is_asked;
use crate::rules::{self, SENT, VOTES, named, validators};
use crate::stands::admissible;
use crate::together::takes_the_place_of;
use crate::voters::voted_for;
use crate::{Motion, Op, VOTE, Voted, seating};

/// Where a validator stands on a motion, when that isn't a vote its person cast themselves.
#[derive(Clone, Copy, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum Stand {
    /// Its person took its vote back, or declined.
    No,
    /// Its vote was cast by whom its person entrusted.
    VotedFor,
}

/// A motion, by its name, and a validator.
type Place = (Vec<u8>, Vec<u8>);

pub(crate) const STAND: Map<Place, Stand> = Map::new("stand/");

/// Each validator whose vote for a motion went to one that takes its place. That is no word on this one,
/// since the other may leave out what this one changes. Kept only of a motion people are asked for.
pub(crate) const MOVED_ON: Set<Place> = Set::new("moved-on/");

pub(crate) fn moves_on(ctx: &ExecCtx, motion: &Motion, voices: &[Vec<u8>]) {
    let id = named(ctx, motion);
    let is_asked = is_asked(ctx, &abi::encode(motion));
    for voice in voices {
        let place = (id.clone(), voice.clone());
        STAND.remove(ctx, &place);
        if is_asked {
            MOVED_ON.insert(ctx, &place);
        }
    }
}

fn moved_from(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Vec<Place>, Error> {
    MOVED_ON.scan(ctx, MOVED_ON.prefix_of(id))
}

/// The validators whose vote went from this motion to one that takes its place, for as long as that one is
/// open with their vote or is being carried out. Until then nobody is asked for their vote or casts it.
pub(crate) fn moved_on(ctx: &QueryCtx, motion: &Motion) -> Result<Vec<Vec<u8>>, Error> {
    let moved = moved_from(ctx, &named(ctx, motion))?.into_iter();
    let mut moved: Vec<Vec<u8>> = moved.map(|(_, key)| key).collect();
    if moved.is_empty() {
        return Ok(moved);
    }
    for (_, sent) in SENT.all(ctx)? {
        if takes_the_place_of(ctx, &sent, motion) && rules::is_on_its_way(ctx, &sent)? {
            return Ok(moved);
        }
    }
    let mut stands_there = Vec::new();
    for (record, voters) in VOTES.all(ctx)? {
        if takes_the_place_of(ctx, &rules::motion_of(&record)?, motion) {
            stands_there.extend(voters);
        }
    }
    moved.retain(|key| stands_there.contains(key));
    Ok(moved)
}

/// A motion is asked for anew, so everyone is asked who has no vote for it, wherever their vote went before.
pub(crate) fn asked_anew(ctx: &ExecCtx, id: &Vec<u8>) -> Result<(), Error> {
    for place in moved_from(ctx, id)? {
        MOVED_ON.remove(ctx, &place);
    }
    Ok(())
}

/// The validators nobody has spoken for on this motion, each with the person who votes for it. One whose
/// vote moved on is spoken for until the motion it went to is over.
fn silent(ctx: &QueryCtx, motion: &Motion) -> Result<Vec<(AccountNumber, Vec<u8>)>, Error> {
    let voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    let moved_on = moved_on(ctx, motion)?;
    let id = named(ctx, motion);
    let mut silent = Vec::new();
    for (key, person) in voted_for(ctx, validators(ctx)?)? {
        let said_no = STAND.get(ctx, &(id.clone(), key.clone()))? == Some(Stand::No);
        let has_spoken = said_no || voters.contains(&key) || moved_on.contains(&key);
        if !has_spoken {
            silent.push((person, key));
        }
    }
    Ok(silent)
}

/// The silent ones a vote may be cast for: a vote for this motion would take back what a person voted
/// for themselves where it takes that motion's place, so they are asked.
fn to_cast(ctx: &QueryCtx, motion: &Motion) -> Result<Vec<(AccountNumber, Vec<u8>)>, Error> {
    let mut silent = silent(ctx, motion)?;
    for (record, voters) in VOTES.all(ctx)? {
        let other = rules::motion_of(&record)?;
        if !takes_the_place_of(ctx, motion, &other) {
            continue;
        }
        let id = named(ctx, &other);
        for key in voters {
            let voted_themselves = !STAND.has(ctx, &(id.clone(), key.clone()));
            if voted_themselves {
                silent.retain(|(_, waits)| *waits != key);
            }
        }
    }
    Ok(silent)
}

fn people(silent: &[(AccountNumber, Vec<u8>)]) -> Vec<AccountNumber> {
    let mut people: Vec<AccountNumber> = silent.iter().map(|(person, _)| *person).collect();
    people.sort_unstable();
    people.dedup();
    people
}

/// A validator's word that its own node executes a version is its person's to give.
pub(crate) fn vouches(motion: &Motion) -> bool {
    matches!(motion, Motion::UpgradeVouched(_))
}

/// Those of `people` who let `by` cast their votes.
fn letting(
    ctx: &QueryCtx,
    mut people: Vec<AccountNumber>,
    by: AccountNumber,
) -> Result<Vec<AccountNumber>, Error> {
    let vote = NamedOp {
        program: ctx.env().program.clone(),
        op: VOTE.to_owned(),
    };
    let entrusted = entrusted_by(ctx, &people, by, vote)?;
    let agreed = agreed_to(ctx, &people, by)?;
    people.retain(|person| entrusted.contains(person) || agreed.contains(person));
    Ok(people)
}

/// Whether anybody lets `by` cast a vote that this motion still lacks.
pub(crate) fn any_for(ctx: &QueryCtx, motion: &Motion, by: AccountNumber) -> Result<bool, Error> {
    Ok(!lent_to(ctx, motion, by)?.is_empty())
}

/// Everyone who lets `by` cast a vote of theirs that this motion still lacks.
pub(crate) fn lent_to(
    ctx: &QueryCtx,
    motion: &Motion,
    by: AccountNumber,
) -> Result<Vec<AccountNumber>, Error> {
    if vouches(motion) {
        return Ok(Vec::new());
    }
    let people = people(&to_cast(ctx, motion)?);
    letting(ctx, people, by)
}

/// The votes of a person that somebody has cast as them. They are asked where their own word stands: they
/// said no, or voted themselves for what this would take the place of.
pub(crate) fn vote_ahead(
    ctx: &ExecCtx,
    motion: &Motion,
    mut voices: Vec<Vec<u8>>,
) -> Result<Vec<Vec<u8>>, Error> {
    let cast = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    voices.retain(|voice| !cast.contains(voice));
    let open = to_cast(ctx, motion)?;
    let is_open = |voice: &Vec<u8>| open.iter().any(|(_, key)| key == voice);
    if vouches(motion) || !voices.iter().all(is_open) {
        return Err(unauthorized(
            "this vote is the person's own to cast: they said no to the motion, or voted for another that changes the same, or it gives their word for what their own computer runs",
        ));
    }
    stand(ctx, motion, &voices, Stand::VotedFor);
    Ok(voices)
}

/// Whether a motion is asked for or voted for and still short of votes. The entrusted ones are cast at the
/// end of the block, and by then it may have passed or given its place to another.
fn wants_votes(ctx: &QueryCtx, motion: &Motion) -> Result<bool, Error> {
    let record = abi::encode(motion);
    let is_open = is_asked(ctx, &record) || VOTES.has(ctx, &record);
    Ok(is_open && seating::waits_for(ctx, motion)?.is_none())
}

pub(crate) fn book(ctx: &ExecCtx, motion: &Motion, by: AccountNumber) -> Result<(), Error> {
    let env = ctx.env();
    let scheduler = env.role(abi::role::SCHEDULER)?.clone();
    let motion = motion.clone();
    let cast = Scheduler::Book {
        when: When::ThisBlock,
        target: env.program.clone(),
        payload: abi::encode(&Op::CastEntrusted {
            motion: motion.clone(),
            by,
        }),
        told: Some(RunRefused::told_as(|refused| Op::CastRefused {
            motion,
            refused,
        })),
    };
    ctx.emit(scheduler, &cast, Reply::None);
    Ok(())
}

/// Books the votes entrusted to whoever just voted, where the motion is still short of votes.
pub(crate) fn follow(ctx: &ExecCtx, motion: &Motion, voter: AccountNumber) -> Result<(), Error> {
    match wants_votes(ctx, motion)? && any_for(ctx, motion, voter)? {
        true => book(ctx, motion, voter),
        false => Ok(()),
    }
}

pub(crate) async fn cast(ctx: &Ctx, motion: Motion, by: AccountNumber) -> Result<(), Error> {
    if !wants_votes(ctx, &motion)? {
        return Ok(());
    }
    admissible(ctx, &motion)?;
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let mut silent = to_cast(ctx, &motion)?;
    let voters = letting(ctx, people(&silent), by)?;
    for person in &voters {
        let vote = Identity::ActAs {
            account: *person,
            by: Some(by),
            what: Doing::Own(VOTE.to_owned()),
        };
        ctx.call::<_, Acted>(identity.clone(), &vote).await?;
    }
    silent.retain(|(person, _)| voters.contains(person));
    let voices: Vec<Vec<u8>> = silent.into_iter().map(|(_, key)| key).collect();
    if !voices.is_empty() {
        stand(ctx, &motion, &voices, Stand::VotedFor);
        let voted = rules::put_in(ctx, &motion, &voters, voices)?;
        if matches!(voted, Voted::Enacted) {
            rules::pass(ctx, motion.clone(), Some(by))?;
        }
    }
    crate::notices::tell_apart(ctx);
    crate::asked::ask_the_rest(ctx, &motion)
}

fn stand(ctx: &ExecCtx, motion: &Motion, voices: &[Vec<u8>], stand: Stand) {
    let id = named(ctx, motion);
    for voice in voices {
        let place = (id.clone(), voice.clone());
        STAND.put(ctx, &place, &stand);
        MOVED_ON.remove(ctx, &place);
    }
}

pub(crate) fn say_no(ctx: &ExecCtx, motion: &Motion, voices: &[Vec<u8>]) {
    stand(ctx, motion, voices, Stand::No);
}

/// The person's no, for each validator they vote for that has no vote in.
pub(crate) fn declines(ctx: &ExecCtx, motion: &Motion, person: AccountNumber) -> Result<(), Error> {
    let theirs = silent(ctx, motion)?.into_iter();
    let theirs = theirs.filter_map(|(voter, key)| (voter == person).then_some(key));
    say_no(ctx, motion, &theirs.collect::<Vec<_>>());
    Ok(())
}

/// The vote that now stands for each of these validators is its person's own.
pub(crate) fn vote_themselves(ctx: &ExecCtx, motion: &Motion, voices: &[Vec<u8>]) {
    let id = named(ctx, motion);
    for voice in voices {
        let place = (id.clone(), voice.clone());
        STAND.remove(ctx, &place);
        MOVED_ON.remove(ctx, &place);
    }
}

fn stands_on(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Vec<(Place, Stand)>, Error> {
    STAND.scan(ctx, STAND.prefix_of(id))
}

/// The motion passed, or can pass no more: how its votes came to stand matters no longer.
pub(crate) fn over(ctx: &ExecCtx, id: &Vec<u8>) -> Result<(), Error> {
    for (place, _) in stands_on(ctx, id)? {
        STAND.remove(ctx, &place);
    }
    asked_anew(ctx, id)
}

/// A motion asked for anew under another name keeps who said no to it; its votes are asked for anew.
pub(crate) fn goes_on_as(ctx: &ExecCtx, before: &Vec<u8>, now: &[u8]) -> Result<(), Error> {
    for (place, stand) in stands_on(ctx, before)? {
        STAND.remove(ctx, &place);
        if stand == Stand::No {
            STAND.put(ctx, &(now.to_vec(), place.1), &stand);
        }
    }
    asked_anew(ctx, before)
}
