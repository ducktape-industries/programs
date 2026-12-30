//! The votes people are asked for through the approvals role: one choice for each person whose
//! validators have not voted, settled in the frame their vote lands in and withdrawn once the motion
//! passes or can pass no more (README, "Asking for a vote").
use std::collections::BTreeSet;

use ::program::within::{Sealed, call, filled_by};
use ::program::{AccountNumber, BlobId, Error, ExecCtx, ProgramId, QueryCtx, Reply, wrong_state};
use approvals_trait::{Choice, Op as Approvals, Settled};
use awaits_contract::{Ending, Ends as _, Unhindered, WorkEnd};
use identity_contract::{AsksAccount as _, CallsAccount as _};
use scheduler_contract::run_apart;
use store::{Map, PageRequest, Set};
use valset_contract::request_key;

use crate::askers::{self, Came};
use crate::entrusted;
use crate::notices::{begins, carried_out, proposed, sent_out, stops, tell_apart, voters_of};
use crate::protocol::START;
use crate::rules::{self, MOVED, VOTES, named, quorum, validators};
use crate::schedule;
use crate::seating::{self, WaitsFor};
use crate::stands::{Stands, stands, stands_whole};
use crate::together::{RULES, changed, code_brought, is_covered, things};
use crate::{Asked, CoreUpdate, Motion, OBJECT, Op, Open, Part, Passed, taken_out};

pub(crate) const ASKED: Map<Vec<u8>, Asked> = Map::new("asked/");
/// Every motion people are asked for, under each thing it changes (`things`).
pub(crate) const UNDER: Set<Place> = Set::new("asked-under/");

type Place = (String, Vec<u8>);

const PAGE: u64 = 20;
const RESTARTS: &str = "Each computer then restarts into the new version by itself, and the network may pause for a moment. Its rules stay the same, so it can be taken back to the version before the same way.";
const TAKES_ITS_SEAT: &str = "The computer then becomes a validator once it is on and has caught up. Until it is, the network runs as it does now.";

fn seat(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Approvals>(ctx)
}

fn at_once(ctx: &ExecCtx, op: &Approvals) {
    if let Some(seat) = seat(ctx) {
        ctx.emit(seat, &Sealed::of::<Approvals>(op), Reply::Wanted);
    }
}

fn apart(ctx: &ExecCtx, op: &Approvals) {
    if let Some(seat) = seat(ctx) {
        run_apart(ctx, seat, Sealed::of::<Approvals>(op).bytes());
    }
}

pub(crate) fn is_asked(ctx: &QueryCtx, motion: &[u8]) -> bool {
    seat(ctx).is_some() && ASKED.has(ctx, &ctx.sha256(motion).to_vec())
}

/// Whoever asks has the votes entrusted to them cast, so nobody asks as somebody else: a right to vote
/// is never passed on. `from` is the path of what the ask came from.
pub(crate) fn ask(
    ctx: &ExecCtx,
    motion: Motion,
    note: String,
    from: Option<String>,
) -> Result<(), Error> {
    identity_contract::in_person(ctx)?;
    let by = ctx.sender_account()?;
    ctx.env().role(abi::role::APPROVALS)?;
    let stands = stands_whole(ctx, &motion)?;
    if let Some(waits_for) = seating::waits_for(ctx, &motion)? {
        let then = match waits_for {
            WaitsFor::ItsComputer => {
                "the computer becomes a validator once it is on and has caught up"
            }
            WaitsFor::Epoch => {
                "it is done by itself once an earlier change of validators has taken effect"
            }
        };
        return Err(wrong_state(format!(
            "nobody is left to ask: enough have approved, and {then}"
        )));
    }
    match stands {
        Stands::Now | Stands::OnceRun(_) => {}
        Stands::From(block, _) => schedule::book(ctx, block, &Op::TellAsked { after: None })?,
        Stands::Over(refusal) => return Err(refusal),
    }
    let id = named(ctx, &motion);
    hold(ctx, &id, files(&motion)?)?;
    withdraw(ctx, &id, at_once)?;
    entrusted::asked_anew(ctx, &id)?;
    let newer = Newer::asked_for(ctx, &motion, by);
    replace(ctx, &newer, None, at_once)?;
    stand_under(ctx, &id, &motion);
    askers::asks(ctx, &id, by, (headline(ctx, &motion, &note)?, from))?;
    let asked = Asked {
        motion: Open::of(&motion),
        by,
        note,
        waits_on: Vec::new(),
        declined: Vec::new(),
    };
    let left = ask_who_is_left(ctx, &id, asked, &motion, &stands, Entrusted::AreCastFirst)?;
    let nobody_is_left = matches!(stands, Stands::Now) && left.is_empty();
    if nobody_is_left {
        return Err(wrong_state(
            "nobody is left to ask: everybody whose account answers for a validator has approved, and any other validator approves with its node's own key (ducktape vote)",
        ));
    }
    if let Some(key) = seating::seats(&motion) {
        seating::call(ctx, key)?;
    }
    MOVED.put(ctx, &id, &ctx.env().time);
    tell_apart(ctx);
    Unhindered(ctx).ending(Ending::later(&id, None))
}

/// Whoever asked for the motion that the request under `key` is for. Nobody for one whose vote no yes ahead
/// casts.
pub(crate) fn for_whom(ctx: &QueryCtx, key: &str) -> Result<Option<AccountNumber>, Error> {
    let id = key.split_once('/').and_then(|(id, _)| abi::unhex(id));
    let Some(asked) = id.map(|id| ASKED.get(ctx, &id)).transpose()?.flatten() else {
        return Ok(None);
    };
    let motion = rules::motion_of(asked.motion.bytes())?;
    Ok((!entrusted::vouches(&motion)).then_some(asked.by))
}

/// What an ask is for in one line: the first of what it says it brings, else what the motion does.
fn headline(ctx: &QueryCtx, motion: &Motion, note: &str) -> Result<String, Error> {
    match note.trim().lines().next() {
        Some(line) => Ok(line.to_owned()),
        None => Ok(proposed(ctx, motion)?.called),
    }
}

/// Takes back what was asked for once nobody has to decide it: the thing it changes is gone, or a part
/// of another vote did the same, which may itself have had it asked for.
pub(crate) fn over(ctx: &ExecCtx, motion: &Motion, end: WorkEnd) -> Result<(), Error> {
    let id = named(ctx, motion);
    entrusted::over(ctx, &id)?;
    if !ASKED.has(ctx, &id) {
        return Ok(());
    }
    take_back(ctx, &id, apart)?;
    askers::hear(ctx, &id, &Came::DoneMeanwhile)?;
    Unhindered(ctx).end(&id, end)
}

/// Whoever asked for the motion, or voted for it, hears that nothing is left to wait for.
fn given_up(ctx: &ExecCtx, id: &Vec<u8>, came: &Came, why: &str) -> Result<(), Error> {
    askers::hear(ctx, id, came)?;
    Unhindered(ctx).end(id, WorkEnd::failed(why))
}

fn stand_under(ctx: &ExecCtx, id: &[u8], motion: &Motion) {
    for thing in things(ctx, motion) {
        UNDER.insert(ctx, &(thing, id.to_vec()));
    }
}

/// Puts a page of what an earlier build was asked for under the things it changes, so the next ask or
/// vote finds it (`upgrade`). A motion this build does not read has no place in what it replaces.
pub(crate) fn index(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let page = ASKED.range(
        ctx,
        &PageRequest {
            after,
            limit: Some(PAGE),
        },
    )?;
    for (id, asked) in &page.items {
        if let Ok(motion) = rules::motion_of(asked.motion.bytes()) {
            stand_under(ctx, id, &motion);
        }
    }
    Ok(page.next)
}

/// Puts a page of who asked an earlier build for a vote among those who hear how one ends (`upgrade`).
pub(crate) fn who_asked(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let page = ASKED.range(
        ctx,
        &PageRequest {
            after,
            limit: Some(PAGE),
        },
    )?;
    for (id, asked) in &page.items {
        let has_asked_since = askers::has_asked(ctx, id, asked.by);
        let motion = rules::motion_of(asked.motion.bytes());
        if let Some(motion) = motion.ok().filter(|_| !has_asked_since) {
            let what = headline(ctx, &motion, &asked.note)?;
            askers::asks(ctx, id, asked.by, (what, None))?;
        }
    }
    Ok(page.next)
}

/// A motion that takes the place of others, each of which changes nothing besides what this one does.
struct Newer<'a> {
    motion: &'a Motion,
    /// All it names as it is asked for, and what it did change once it was carried out.
    changes: BTreeSet<String>,
    by: Option<AccountNumber>,
}

impl<'a> Newer<'a> {
    fn asked_for(ctx: &QueryCtx, motion: &'a Motion, by: AccountNumber) -> Newer<'a> {
        Newer {
            motion,
            changes: things(ctx, motion),
            by: Some(by),
        }
    }

    fn carried_out(
        ctx: &QueryCtx,
        motion: &'a Motion,
        passed: &Passed,
    ) -> Result<Newer<'a>, Error> {
        Ok(Newer {
            motion,
            changes: changed(ctx, passed),
            by: crate::passed::by(ctx, &named(ctx, motion))?,
        })
    }

    fn takes_the_place_of(&self, ctx: &QueryCtx, id: &Vec<u8>) -> Result<bool, Error> {
        let Some(asked) = ASKED.get(ctx, id)? else {
            return Ok(false);
        };
        let other = rules::motion_of(asked.motion.bytes())?;
        Ok(other != *self.motion && is_covered(ctx, &other, &self.changes))
    }
}

/// Where a walk of `replace` goes on, and the time from which on a word is later than its motion's.
struct Walked {
    after: Option<Place>,
    since: u64,
}

/// Takes back what a motion takes the place of: a page of what is asked for that changes a thing it
/// changes, the first in the frame that asks for it or hears what it changed, each other in a run of its
/// own. By then one may have been asked for or voted for since, which is a later word than the motion's
/// and stays.
fn replace(
    ctx: &ExecCtx,
    newer: &Newer<'_>,
    walked: Option<Walked>,
    send: fn(&ExecCtx, &Approvals),
) -> Result<(), Error> {
    let after = walked.as_ref().and_then(|walked| walked.after.as_ref());
    let mut left = PAGE;
    for thing in &newer.changes {
        let mut range = UNDER.prefix_of(thing).limit(left);
        match after {
            Some(after) if after.0 > *thing => continue,
            Some(after) if after.0 == *thing => range = range.after(UNDER.key(after)),
            _ => {}
        }
        for place in UNDER.scan(ctx, range)? {
            left -= 1;
            let id = &place.1;
            let moved = MOVED.get(ctx, id)?.unwrap_or_default();
            let is_a_later_word = walked.as_ref().is_some_and(|walked| moved >= walked.since);
            if !is_a_later_word && newer.takes_the_place_of(ctx, id)? {
                take_back(ctx, id, send)?;
                given_up(
                    ctx,
                    id,
                    &Came::Replaced(newer.by),
                    "another motion took its place, which changes all this one does",
                )?;
            }
            if left == 0 {
                let since = walked.as_ref();
                let since = since.map_or(ctx.env().time, |walked| walked.since);
                let next = Op::ReplaceAsked {
                    motion: newer.motion.clone(),
                    since,
                    after: place,
                };
                run_apart(ctx, ctx.env().program.clone(), abi::encode(&next));
                return Ok(());
            }
        }
    }
    Ok(())
}

pub(crate) fn replace_next(
    ctx: &ExecCtx,
    motion: &Motion,
    since: u64,
    after: Place,
) -> Result<(), Error> {
    let id = named(ctx, motion);
    let newer = match (ASKED.get(ctx, &id)?, crate::passed::passed(ctx, &id)?) {
        (Some(asked), _) => Newer::asked_for(ctx, motion, asked.by),
        (None, Some(passed)) => Newer::carried_out(ctx, motion, &passed)?,
        (None, None) => return Ok(()),
    };
    let after = Some(after);
    replace(ctx, &newer, Some(Walked { after, since }), at_once)
}

/// Once every program a passed motion's ops went to has answered.
pub(crate) fn took_the_place(ctx: &ExecCtx, motion: &Motion, passed: &Passed) -> Result<(), Error> {
    let newer = Newer::carried_out(ctx, motion, passed)?;
    let from_the_first = Walked {
        after: None,
        since: passed.at + 1,
    };
    replace(ctx, &newer, Some(from_the_first), apart)
}

/// What becomes of the votes entrusted to whoever asked, before the people still to vote are asked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entrusted {
    /// They are cast in a run of their own, which asks the people left after it (`ask_the_rest`).
    AreCastFirst,
    /// That run is over, so nothing waits for it.
    WereCast,
}

/// Asks whoever has still to vote for a motion, once the run for its entrusted votes is over.
pub(crate) fn ask_the_rest(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let id = named(ctx, motion);
    let Some(asked) = ASKED.get(ctx, &id)? else {
        return Ok(());
    };
    let stands = stands(ctx, motion)?;
    ask_who_is_left(ctx, &id, asked, motion, &stands, Entrusted::WereCast).map(drop)
}

/// Who has still to vote, each asked once.
fn ask_who_is_left(
    ctx: &ExecCtx,
    id: &[u8],
    mut asked: Asked,
    motion: &Motion,
    stands: &Stands,
    entrusted: Entrusted,
) -> Result<Vec<AccountNumber>, Error> {
    let left = match stands {
        Stands::Now => still_to_vote(ctx, motion, &asked.declined)?,
        Stands::From(..) | Stands::OnceRun(_) | Stands::Over(_) => Vec::new(),
    };
    let some_are_entrusted = entrusted == Entrusted::AreCastFirst
        && !left.is_empty()
        && entrusted::any_for(ctx, motion, asked.by)?;
    if some_are_entrusted {
        ASKED.put(ctx, &id.to_vec(), &asked);
        entrusted::book(ctx, motion, asked.by)?;
        return Ok(left);
    }
    let gone = asked.waits_on.iter().filter(|who| !left.contains(who));
    for who in gone {
        at_once(ctx, &withdrawal(id, *who));
    }
    let unasked: Vec<AccountNumber> = left
        .iter()
        .filter(|who| !asked.waits_on.contains(who))
        .copied()
        .collect();
    if !unasked.is_empty() {
        let why = words(ctx, motion, &asked)?;
        for who in unasked {
            let request = request(ctx, id, motion, &why, who)?;
            call(ctx, &request)?;
        }
    }
    asked.waits_on.clone_from(&left);
    ASKED.put(ctx, &id.to_vec(), &asked);
    Ok(left)
}

fn still_to_vote(
    ctx: &QueryCtx,
    motion: &Motion,
    declined: &[AccountNumber],
) -> Result<Vec<AccountNumber>, Error> {
    if seating::waits_for(ctx, motion)?.is_some() {
        return Ok(Vec::new());
    }
    let mut voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    voters.extend(entrusted::moved_on(ctx, motion)?);
    let mut left = Vec::new();
    for who in voters_of(ctx)?.still_to_vote(&voters) {
        let somebody_signs = ctx.why_nobody_signs(who)?.is_none();
        if somebody_signs && !declined.contains(&who) {
            left.push(who);
        }
    }
    Ok(left)
}

fn request(
    ctx: &QueryCtx,
    id: &[u8],
    motion: &Motion,
    why: &str,
    who: AccountNumber,
) -> Result<Approvals, Error> {
    let since = ctx.env().height.saturating_sub(1);
    let motion = motion.clone();
    Ok(Approvals::Ask(Choice {
        key: request_key(id, who),
        decline: abi::encode(&Op::Decline(motion.clone())),
        approve: abi::encode(&Op::VoteSince { motion, since }),
        why: why.to_owned(),
        signers: vec![who],
        from: link_to(ctx, id)?,
    }))
}

/// The link of a vote, which names its network by its name and its genesis: none where the network keeps
/// no record of its founding.
fn link_to(ctx: &QueryCtx, id: &[u8]) -> Result<Option<String>, Error> {
    let env = ctx.env();
    let Some(start) = START.get(ctx)? else {
        return Ok(None);
    };
    let name = String::from_utf8_lossy(&env.chain_id);
    let chain = ducklink::ChainId::of(&name, &start.founding().genesis);
    let tail = vec![OBJECT.to_owned(), abi::hex(id)];
    let link = chain.and_then(|chain| ducklink::Link::new(chain, &env.program, tail).ok());
    Ok(link.map(|link| link.to_string()))
}

fn withdrawal(id: &[u8], who: AccountNumber) -> Approvals {
    let key = request_key(id, who);
    let settled = Settled::TakenBack;
    Approvals::Settle { key, settled }
}

fn files_line(id: &[u8]) -> Vec<u8> {
    [b"asked/", id, b"/"].concat()
}

/// Holds files a motion puts in force, however soon whoever brought them lets go: for as long as people
/// are asked for it, and as it passes until the programs its ops go to have answered.
fn hold(ctx: &ExecCtx, id: &[u8], files: impl IntoIterator<Item = BlobId>) -> Result<(), Error> {
    for file in files {
        let line = [files_line(id), abi::encode(&file)].concat();
        ctx.blob_hold_on(file, line)?;
    }
    Ok(())
}

fn files(motion: &Motion) -> Result<BTreeSet<BlobId>, Error> {
    Ok(match motion {
        Motion::Core(core) => schedule::files(&core.platforms).collect(),
        Motion::CoreUpdate(update) => {
            schedule::files(&schedule::asked(update)?.platforms).collect()
        }
        Motion::Web { archive } => BTreeSet::from([*archive]),
        Motion::WebUpdate(update) => BTreeSet::from([update.archive]),
        Motion::Role { role, op } => code_brought(role, op).into_iter().collect(),
        Motion::Together(parts) => {
            let mut held = BTreeSet::new();
            for part in parts {
                held.extend(files(&part.motion())?);
            }
            held
        }
        _ => BTreeSet::new(),
    })
}

fn withdraw(
    ctx: &ExecCtx,
    id: &Vec<u8>,
    send: fn(&ExecCtx, &Approvals),
) -> Result<Option<Asked>, Error> {
    let Some(asked) = ASKED.get(ctx, id)? else {
        return Ok(None);
    };
    for who in &asked.waits_on {
        send(ctx, &withdrawal(id, *who));
    }
    ASKED.remove(ctx, id);
    for thing in things(ctx, &rules::motion_of(asked.motion.bytes())?) {
        UNDER.remove(ctx, &(thing, id.clone()));
    }
    Ok(Some(asked))
}

fn take_back(ctx: &ExecCtx, id: &Vec<u8>, send: fn(&ExecCtx, &Approvals)) -> Result<(), Error> {
    if let Some(asked) = withdraw(ctx, id, send)? {
        ctx.blob_release_lines(files_line(id));
        seating::let_go(ctx, &rules::motion_of(asked.motion.bytes())?);
    }
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<(), Error> {
    let page = ASKED.range(
        ctx,
        &PageRequest {
            after,
            limit: Some(PAGE),
        },
    )?;
    for (id, asked) in page.items {
        let motion = rules::motion_of(asked.motion.bytes())?;
        if let Some(anew) = on_newer_rules(ctx, &motion)? {
            go_on(ctx, &id, asked, &motion, &anew)?;
            continue;
        }
        let stands = stands(ctx, &motion)?;
        match stands {
            Stands::Over(refusal) => {
                entrusted::over(ctx, &id)?;
                take_back(ctx, &id, at_once)?;
                let why = &refusal.message;
                given_up(ctx, &id, &Came::Void(why.clone()), why)?;
            }
            Stands::Now | Stands::From(..) | Stands::OnceRun(_) => {
                let declined = asked.declined.clone();
                let first = Entrusted::AreCastFirst;
                ask_who_is_left(ctx, &id, asked, &motion, &stands, first)?;
                let cannot_pass = passes_only_with(ctx, &declined, &motion)?;
                let the_last = declined.last().copied();
                if let Some(by) = the_last.filter(|_| cannot_pass) {
                    given_up(ctx, &id, &Came::Declined(by), &needs(&declined))?;
                }
            }
        }
    }
    if page.next.is_some() {
        tell_page_apart(ctx, page.next);
    }
    Ok(())
}

fn passes_only_with(
    ctx: &QueryCtx,
    declined: &[AccountNumber],
    motion: &Motion,
) -> Result<bool, Error> {
    if declined.is_empty() {
        return Ok(false);
    }
    let voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    let seated = validators(ctx)?.len();
    let held_back = voters_of(ctx)?.held_back_by(declined, &voters);
    Ok(seated - held_back < quorum(seated))
}

fn needs(declined: &[AccountNumber]) -> String {
    let who: Vec<String> = declined.iter().map(ToString::to_string).collect();
    let who = who.join(", ");
    format!(
        "account {who} declined, and it goes through only with their approval: it stays open, should they approve after all"
    )
}

fn tell_page_apart(ctx: &ExecCtx, after: Option<Vec<u8>>) {
    let itself = ctx.env().program.clone();
    run_apart(ctx, itself, abi::encode(&Op::TellAsked { after }));
}

pub(crate) fn tell_from_the_first(ctx: &ExecCtx) {
    if seat(ctx).is_some() {
        tell_page_apart(ctx, None);
    }
}

/// The ask for newer rules: one at a time, since each takes the place of the one before it.
fn of_rules(ctx: &QueryCtx) -> Result<Option<Asked>, Error> {
    let under = UNDER.scan(ctx, UNDER.prefix_of(&RULES.to_owned()).limit(1))?;
    match under.first() {
        Some((_, id)) => ASKED.get(ctx, id),
        None => Ok(None),
    }
}

pub(crate) fn rules_asked(ctx: &QueryCtx) -> Result<Option<Asked>, Error> {
    let Some(asked) = of_rules(ctx)? else {
        return Ok(None);
    };
    let stands = stands(ctx, &rules::motion_of(asked.motion.bytes())?)?;
    Ok((!matches!(stands, Stands::Over(_))).then_some(asked))
}

/// A validator's node runs another version than before, so newer rules people are asked for, or wait to
/// be asked for, may stand otherwise now.
pub(crate) fn runs_another(ctx: &ExecCtx) -> Result<(), Error> {
    if of_rules(ctx)?.is_some() {
        tell_from_the_first(ctx);
    }
    Ok(())
}

/// Takes a passed motion's requests back, and holds what its ops bring until they are carried: their
/// programs are asked in later runs, and what they take they hold themselves.
pub(crate) fn passed(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let id = named(ctx, motion);
    entrusted::over(ctx, &id)?;
    let is_on_its_way = rules::is_on_its_way(ctx, motion)?;
    if is_on_its_way {
        let mut files = files(motion)?;
        files.retain(|file| ctx.blob_stat(*file).is_some());
        hold(ctx, &id, files)?;
    }
    match is_on_its_way {
        true => withdraw(ctx, &id, apart).map(drop),
        false => take_back(ctx, &id, apart),
    }
}

/// Lets go of what a passed motion's ops brought, now that every program they went to has answered.
pub(crate) fn carried(ctx: &ExecCtx, motion: &Motion) {
    let id = named(ctx, motion);
    let is_asked_for_anew = ASKED.has(ctx, &id);
    if !is_asked_for_anew {
        ctx.blob_release_lines(files_line(&id));
    }
}

/// The motion with its core put on the decision just made, where that was one for newer rules and the
/// core it names stood until then.
fn on_newer_rules(ctx: &QueryCtx, motion: &Motion) -> Result<Option<Motion>, Error> {
    let on = |update: &Open<CoreUpdate>| -> Result<Option<Open<CoreUpdate>>, Error> {
        let update = schedule::asked(update)?;
        let decisions = schedule::decisions(ctx)?;
        let last_was_rules = schedule::RULES_DECIDED.get(ctx)? == Some(decisions);
        let stood_until_now = last_was_rules && update.previous + 1 == decisions;
        Ok(stood_until_now.then(|| {
            Open::of(&CoreUpdate {
                previous: decisions,
                ..update
            })
        }))
    };
    match motion {
        Motion::CoreUpdate(update) => Ok(on(update)?.map(Motion::CoreUpdate)),
        Motion::Together(parts) => {
            let mut parts = parts.clone();
            let core = parts.iter_mut().find_map(|part| match part {
                Part::Core(update) => Some(update),
                _ => None,
            });
            let Some(core) = core else {
                return Ok(None);
            };
            let Some(update) = on(core)? else {
                return Ok(None);
            };
            *core = update;
            Ok(Some(Motion::Together(parts)))
        }
        _ => Ok(None),
    }
}

/// Whether a motion newer rules made void is asked for anew on them (`go_on`).
pub(crate) fn goes_on(ctx: &QueryCtx, motion: &Motion) -> Result<bool, Error> {
    Ok(is_asked(ctx, &abi::encode(motion)) && on_newer_rules(ctx, motion)?.is_some())
}

/// Asks for what was asked for before newer rules were decided anew on that decision, once it is active.
fn go_on(
    ctx: &ExecCtx,
    before: &Vec<u8>,
    asked: Asked,
    was: &Motion,
    motion: &Motion,
) -> Result<(), Error> {
    withdraw(ctx, before, at_once)?;
    let anew = "newer rules were decided, and it is asked for anew on them";
    rules::dropped(ctx, was, WorkEnd::withdrawn(anew))?;
    Unhindered(ctx).end(before, WorkEnd::failed(anew))?;
    let id = named(ctx, motion);
    entrusted::goes_on_as(ctx, before, &id)?;
    askers::go_on_as(ctx, before, &id)?;
    let somebody_asked_since = ASKED.has(ctx, &id);
    if !somebody_asked_since {
        hold(ctx, &id, files(motion)?)?;
        stand_under(ctx, &id, motion);
        let stands = stands(ctx, motion)?;
        if let Stands::From(block, _) = &stands {
            schedule::book(ctx, *block, &Op::TellAsked { after: None })?;
        }
        let asked = Asked {
            motion: Open::of(motion),
            waits_on: Vec::new(),
            ..asked
        };
        ask_who_is_left(ctx, &id, asked, motion, &stands, Entrusted::AreCastFirst)?;
        MOVED.put(ctx, &id, &ctx.env().time);
    }
    ctx.blob_release_lines(files_line(before));
    Ok(())
}

pub(crate) fn voted(ctx: &ExecCtx, motion: &Motion, who: &[AccountNumber]) -> Result<(), Error> {
    answered(ctx, motion, who, true)
}

pub(crate) fn unvoted(ctx: &ExecCtx, motion: &Motion, who: &[AccountNumber]) -> Result<(), Error> {
    answered(ctx, motion, who, false)
}

pub(crate) fn decline(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let who = ctx.sender_account()?;
    let asked = ASKED.get(ctx, &named(ctx, motion))?;
    let was_asked =
        asked.is_some_and(|asked| [asked.waits_on, asked.declined].concat().contains(&who));
    if !was_asked {
        return Err(wrong_state(
            "no request for this waits on you: it was approved, it can be approved no more, or you approved it yourself (Unvote takes that back)",
        ));
    }
    entrusted::declines(ctx, motion, who)?;
    answered(ctx, motion, &[who], false)?;
    tell_from_the_first(ctx);
    Ok(())
}

fn answered(
    ctx: &ExecCtx,
    motion: &Motion,
    who: &[AccountNumber],
    approved: bool,
) -> Result<(), Error> {
    let id = named(ctx, motion);
    let Some(mut asked) = ASKED.get(ctx, &id)? else {
        return Ok(());
    };
    let waited = asked.waits_on.clone();
    asked.waits_on.retain(|other| !who.contains(other));
    asked.declined.retain(|other| !who.contains(other));
    if !approved {
        asked.declined.extend(who);
    }
    ASKED.put(ctx, &id, &asked);
    for by in who.iter().copied().filter(|who| waited.contains(who)) {
        let key = request_key(&id, by);
        let settled = match approved {
            true => Settled::Approved { by },
            false => Settled::Declined { by },
        };
        at_once(ctx, &Approvals::Settle { key, settled });
    }
    Ok(())
}

fn words(ctx: &QueryCtx, motion: &Motion, asked: &Asked) -> Result<String, Error> {
    let name = ctx.called(asked.by)?;
    let by = name.rsplit('/').next().unwrap_or(&name);
    let seated = validators(ctx)?.len();
    let once = match quorum(seated) {
        1 => "Your approval is enough.".to_owned(),
        needed => format!("It happens once {needed} of {seated} have approved."),
    };
    let (asks, then, otherwise) = match motion {
        Motion::CoreUpdate(_) => (
            "for your approval to update the software this network runs".to_owned(),
            RESTARTS.to_owned(),
            "If you decline, nothing changes.",
        ),
        Motion::Together(parts) => (
            format!("for your approval to {}", carried_out(parts)),
            match parts.iter().any(|part| matches!(part, Part::Core(_))) {
                true => RESTARTS.to_owned(),
                false => "Each then changes over by itself.".to_owned(),
            },
            "If you decline, nothing changes.",
        ),
        Motion::Role { role, op } if taken_out(role, op).is_none() => (
            format!("for your approval to {}", sent_out(role, op)),
            String::new(),
            "If you decline, nothing changes.",
        ),
        Motion::Begin(_) => (
            "for your approval to begin the new rules of this network's software".to_owned(),
            "The new rules then begin for every computer a little later. This cannot be undone, and a computer still on an older version stops following the network until it is updated.".to_owned(),
            "If you decline, the network keeps the rules it has.",
        ),
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => (
            "you to approve new rules".to_owned(),
            begins(ctx, change, "after this was asked")?,
            "If you decline, nothing changes.",
        ),
        other => {
            let proposed = proposed(ctx, other)?;
            let instead = proposed.instead.unwrap_or_default();
            let asks = format!("you to approve {}. {instead}", proposed.called);
            let asks = asks.trim_end_matches(['.', ' ']).to_owned();
            let takes_its_seat = seating::seats(other).map(|_| TAKES_ITS_SEAT.to_owned());
            (
                asks,
                takes_its_seat.unwrap_or_default(),
                "If you decline, nothing changes.",
            )
        }
    };
    let headline = format!("{by} asks {asks}");
    let stops = stops(ctx, motion)?.unwrap_or_default();
    let note = asked.note.trim();
    let lines = [&headline, note, &once, &then, &stops, otherwise];
    let said: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    Ok(said.join("\n"))
}
