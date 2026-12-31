//! Whom a waiting vote is told to: the accounts that manage the validators still to vote, each by a
//! notice this program words, withdrawn as they vote and once nothing waits for them. An op that moves
//! a vote or a seat books the telling as a run of its own, so what refuses there never costs the vote.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use abi::kernel::validators::PREPARATION_BYTES;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::CallsAccount as _;
use notifications_trait::{Relation, Report, Strength};
use notifier_trait::{Actor, Change, Object, Reason, Words};
use programs_role::{Does, Doing, Op as Programs};
use scheduler_role::run_apart;
use store::Map;

use crate::asked::is_asked;
use crate::askers::ASK;
use crate::candidates::LOSES_TWO_AND_SPARES_ONE;
use crate::ended::ENDED;
use crate::passed::RESULT;
use crate::protocol::{Activation, Upgrade};
use crate::rules::{
    MEMBERS, VOTES, block_time, member_cap, motion_of, preparation_memory, validators,
};
use crate::schedule::Schedule;
use crate::stands::can_pass;
use crate::voters::{account_of, seat_of, voted_for};
use crate::{
    Few, Motion, OBJECT, Op, Part, QueryPolicy, Setting, programs_op, seating, stops_after,
    taken_out,
};

pub(crate) const TOLD: Map<Vec<u8>, Told> = Map::new("told/");

const YOUR_APPROVAL: &str = "Your approval is needed.";

/// A motion whose vote someone was told of, and who.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Told {
    pub(crate) motion: Vec<u8>,
    pub(crate) to: Vec<AccountNumber>,
}

struct Waits {
    now: Told,
    proposed_by: Actor,
}

/// Each validator that somebody's account votes for, and whose.
pub(crate) struct VotersOf(Vec<(Vec<u8>, AccountNumber)>);

pub(crate) fn voters_of(ctx: &QueryCtx) -> Result<VotersOf, Error> {
    Ok(VotersOf(voted_for(ctx, validators(ctx)?)?))
}

impl VotersOf {
    pub(crate) fn still_to_vote(&self, voters: &[Vec<u8>]) -> Vec<AccountNumber> {
        let left = self.0.iter().filter(|(key, _)| !voters.contains(key));
        let mut to: Vec<AccountNumber> = left.map(|(_, voter)| *voter).collect();
        to.sort_unstable();
        to.dedup();
        to
    }

    /// How many of these accounts' validators have no vote in.
    pub(crate) fn held_back_by(&self, accounts: &[AccountNumber], voters: &[Vec<u8>]) -> usize {
        let left = self.0.iter().filter(|(key, _)| !voters.contains(key));
        left.filter(|(_, voter)| accounts.contains(voter)).count()
    }

    pub(crate) fn voter_for(&self, validator: &[u8]) -> Option<AccountNumber> {
        let mut voted_for = self.0.iter();
        let (_, voter) = voted_for.find(|(key, _)| key == validator)?;
        Some(*voter)
    }
}

pub(crate) fn tell_apart(ctx: &ExecCtx) {
    if notifications_trait::seated(ctx).is_some() {
        run_apart(ctx, ctx.env().program.clone(), abi::encode(&Op::Tell));
    }
    crate::asked::tell_from_the_first(ctx);
    crate::hearing::hear_identity(ctx);
}

pub(crate) fn tell(ctx: &ExecCtx) -> Result<(), Error> {
    let mut told: BTreeMap<Vec<u8>, Told> = TOLD.all(ctx)?.into_iter().collect();
    for Waits { now, proposed_by } in still_to_vote(ctx)? {
        let id = ctx.sha256(now.motion.clone()).to_vec();
        if told.remove(&id).as_ref() != Some(&now) {
            asks(ctx, &id, proposed_by, &now.to)?;
            TOLD.put(ctx, &id, &now);
        }
    }
    for id in told.into_keys() {
        asks(ctx, &id, Actor::Program(ctx.env().program.clone()), &[])?;
        TOLD.remove(ctx, &id);
    }
    Ok(())
}

fn still_to_vote(ctx: &QueryCtx) -> Result<Vec<Waits>, Error> {
    let votes = VOTES.all(ctx)?;
    if votes.is_empty() {
        return Ok(Vec::new());
    }
    let voters_of = voters_of(ctx)?;
    let schedule = Schedule::read(ctx)?;
    let mut waiting = Vec::new();
    for (motion, voters) in votes {
        let read = motion_of(&motion)?;
        let can_pass = can_pass(ctx, &schedule, &read);
        let to = voters_of.still_to_vote(&voters);
        let hears_by_a_request = is_asked(ctx, &motion);
        let needs_votes = can_pass.is_ok() && seating::waits_for(ctx, &read)?.is_none();
        let calls_for_someone = needs_votes && !to.is_empty() && !hears_by_a_request;
        let Some(first) = voters.first().filter(|_| calls_for_someone) else {
            continue;
        };
        waiting.push(Waits {
            now: Told { motion, to },
            proposed_by: match voters_of.voter_for(first) {
                Some(voter) => Actor::Account(voter),
                None => Actor::Key(first.clone()),
            },
        });
    }
    Ok(waiting)
}

fn asks(ctx: &ExecCtx, id: &[u8], actor: Actor, to: &[AccountNumber]) -> Result<(), Error> {
    let told = (Reason::Assignment, Strength::of_act_by(&actor, true));
    report(ctx, (OBJECT, id), actor, told, to)
}

pub(crate) fn report(
    ctx: &ExecCtx,
    (kind, id): (&str, &[u8]),
    actor: Actor,
    (reason, strength): (Reason, Strength),
    to: &[AccountNumber],
) -> Result<(), Error> {
    let relations = to.iter().map(|recipient| Relation {
        recipient: *recipient,
        reason: reason.clone(),
        detail: Vec::new(),
    });
    let report = Report {
        object: Object::new(kind, abi::hex(id))?,
        actor,
        relations: relations
            .map(|related| related.noted(Some(strength)))
            .collect(),
    };
    notifications_trait::try_report(ctx, vec![report]);
    Ok(())
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let object = &change.source.object;
    let Some(id) = abi::unhex(object.id()) else {
        return Ok(None);
    };
    match object.kind() {
        OBJECT => of_a_vote_that_waits(ctx, &id),
        RESULT => crate::passed::words(ctx, &id),
        ASK => crate::askers::words(ctx, &id, change.recipient),
        ENDED => crate::ended::words(ctx),
        _ => Ok(None),
    }
}

fn of_a_vote_that_waits(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<Words>, Error> {
    let Some(told) = TOLD.get(ctx, id)? else {
        return Ok(None);
    };
    let motion = motion_of(&told.motion)?;
    if can_pass(ctx, &Schedule::read(ctx)?, &motion).is_err() {
        return Ok(None);
    }
    let votes = VOTES.get(ctx, &told.motion)?.unwrap_or_default();
    let by = match votes.first() {
        Some(proposer) => voter(ctx, proposer)?,
        None => return Ok(None),
    };
    let Proposed {
        called,
        proposes,
        instead,
    } = proposed(ctx, &motion)?;
    let body = instead
        .into_iter()
        .chain(stops(ctx, &motion)?)
        .chain([YOUR_APPROVAL.to_owned()]);
    let item = [OBJECT.to_owned(), abi::hex(id)];
    Ok(Some(Words {
        waits: true,
        ..Words::of(
            &ctx.env().program,
            &item,
            called,
            format!("{by} proposes {proposes}"),
            body.collect::<Vec<_>>().join(" "),
        )
    }))
}

/// What a motion is for: `called` names it where it stands alone, `proposes` is what stands after "proposes".
pub(crate) struct Proposed {
    pub(crate) called: String,
    proposes: String,
    pub(crate) instead: Option<String>,
}

impl Proposed {
    fn does(does: String) -> Proposed {
        Proposed {
            proposes: format!("to {does}"),
            called: does,
            instead: None,
        }
    }
}

pub(crate) fn stops(ctx: &QueryCtx, motion: &Motion) -> Result<Option<String>, Error> {
    Ok(stops_after(&validators(ctx)?, motion).map(stops_with))
}

pub(crate) fn stops_with(few: Few) -> String {
    let Few { validators, spare } = few;
    let left = few.left();
    let are = if spare == 1 { "is" } else { "are" };
    let stops = match spare {
        0 => "stops whenever one of them is off or can't be reached.".to_owned(),
        spare => format!(
            "goes on with one of them off, until {spare} {are} lost for good and taken out: then the {left} left all have to be on."
        ),
    };
    let enough = format!(
        "With {LOSES_TWO_AND_SPARES_ONE} it goes on with one off, even after two are lost for good and taken out."
    );
    format!("With {validators} validators the network {stops} {enough}")
}

pub(crate) fn proposed(ctx: &QueryCtx, motion: &Motion) -> Result<Proposed, Error> {
    let called = |called: &str| (called.to_owned(), None);
    let (called, instead) = match motion {
        Motion::Promote { key } => (format!("{} as a validator", computer(ctx, key)?), None),
        Motion::Demote { key } => {
            let instead = "It stays in the network as an ordinary computer.";
            let computer = computer(ctx, key)?;
            (
                format!("taking {computer} out of the validators"),
                Some(instead.to_owned()),
            )
        }
        Motion::Remove { key } => (removing(ctx, key)?, None),
        Motion::Door { open: true } => called("letting any computer join"),
        Motion::Door { open: false } => called("letting computers join by invite only"),
        Motion::End { ended: true } => {
            let instead = "Everyone in it is told who ended it.";
            (
                "ending this network for everyone".to_owned(),
                Some(instead.to_owned()),
            )
        }
        Motion::End { ended: false } => called("going on with this network after all"),
        Motion::Role { role, op } => match taken_out(role, op) {
            Some(key) => (removing(ctx, &key)?, None),
            None => return Ok(Proposed::does(sent_out(role, op))),
        },
        Motion::Queries { policy } => called(match policy {
            QueryPolicy::Signed => "letting anyone with a key read this network",
            QueryPolicy::Open => "letting anyone read this network",
            QueryPolicy::Closed => "letting only the people here read this network",
        }),
        Motion::ImportProtocol(_) => called("recording this network's first rules"),
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => (
            "new rules".to_owned(),
            Some(begins(ctx, change, "from now")?),
        ),
        Motion::Begin(begin) => {
            let begins = format!(
                "Version {} begins soon after enough have approved.",
                begin.version
            );
            ("new rules".to_owned(), Some(begins))
        }
        Motion::Core(_) | Motion::CoreUpdate(_) => {
            called("a new version of the network's software")
        }
        Motion::Web { .. } | Motion::WebUpdate(_) => called("a new web app"),
        Motion::Together(parts) => return Ok(Proposed::does(carried_out(parts))),
        Motion::Setting(Setting::Limits(Some(_))) => called("new work limits"),
        Motion::Setting(Setting::Limits(None)) => called("running without work limits"),
        Motion::Setting(Setting::MemberCap { members }) => {
            let now = member_cap(ctx)?;
            let instead = format!("{members} instead of {now}.");
            ("a new computer limit".to_owned(), Some(instead))
        }
        Motion::Setting(Setting::BlockTime { millis }) => {
            let now = block_time(ctx)?.now.map(seconds);
            let instead = now
                .map(|now| format!(" instead of {now}"))
                .unwrap_or_default();
            let instead = format!("{} seconds{instead}.", seconds(*millis));
            ("a new save interval".to_owned(), Some(instead))
        }
        Motion::Setting(Setting::PreparationMemory { bytes }) => {
            let now = preparation_memory(ctx)?.now.unwrap_or(PREPARATION_BYTES);
            let instead = format!("{} MB instead of {} MB.", bytes >> 20, now >> 20);
            let called = "a new memory limit for preparing updates";
            (called.to_owned(), Some(instead))
        }
    };
    Ok(Proposed {
        proposes: called.clone(),
        called,
        instead,
    })
}

pub(crate) fn sent_out(role: &str, op: &[u8]) -> String {
    carried_out(&[Part::Role {
        role: role.to_owned(),
        op: op.to_vec(),
        with: Vec::new(),
    }])
}

/// What a motion of several parts does, as `update the web app and remove the program acme/app`. Anyone
/// may ask for one with any note, so each kind of change is said here, and a role's op that changes no
/// program and takes no computer out counts as a setting of that role's program.
pub(crate) fn carried_out(parts: &[Part]) -> String {
    let mut updated = Vec::new();
    let mut settings: BTreeMap<&str, usize> = BTreeMap::new();
    let mut ops = Vec::new();
    let mut out = Vec::new();
    for part in parts {
        match part {
            Part::Core(_) => updated.push("the software its computers run".to_owned()),
            Part::Web(_) => updated.push("the web app".to_owned()),
            Part::Role { role, op, .. } => match programs_op(role, op) {
                Some(op) if !op.changes().is_empty() => ops.push(op),
                _ => match taken_out(role, op) {
                    Some(key) => out.push(format!(
                        "take the computer {} out of the network",
                        first_digits(&key)
                    )),
                    None => *settings.entry(role).or_default() += 1,
                },
            },
        }
    }
    let doings: Vec<Doing<'_>> = ops.iter().flat_map(Programs::doings).collect();
    let does = |does: Does<'_>| {
        let such = doings.iter().filter(move |doing| doing.does == does);
        such.map(|doing| doing.program).collect::<Vec<&str>>()
    };
    updated.extend(called(&does(Does::Updates)));
    let updates = (!updated.is_empty()).then(|| format!("update {}", listed(&updated)));
    let to_each = [
        (Does::Adds, "add", ""),
        (Does::Removes, "remove", ""),
        (Does::Hooks, "tell", " of every op"),
        (Does::Unhooks, "stop telling", " of every op"),
    ];
    let to_each = to_each.into_iter().filter_map(|(kind, before, after)| {
        let programs = called(&does(kind))?;
        Some(format!("{before} {programs}{after}"))
    });
    let renames = doings.iter().filter_map(|doing| match doing.does {
        Does::RenamesTo(to) => Some(format!("rename the program {} to {to}", doing.program)),
        _ => None,
    });
    let fills = doings.iter().filter_map(|doing| {
        let program = doing.program;
        Some(match doing.fills? {
            [] => format!("leave the program {program} with no role"),
            [role] => format!("let the program {program} fill the role {role}"),
            roles => format!("let the program {program} fill the roles {}", listed(roles)),
        })
    });
    let settings = settings.into_iter().map(|(role, count)| match count {
        1 => format!("change a setting of the {role} program"),
        several => format!("change {several} settings of the {role} program"),
    });
    let does = updates.into_iter().chain(to_each).chain(renames);
    let mut does: Vec<String> = does.chain(fills).chain(out).chain(settings).collect();
    if let [_, .., last] = does.as_mut_slice() {
        last.insert_str(0, "and ");
    }
    does.join(", ")
}

fn called(programs: &[&str]) -> Option<String> {
    match programs {
        [] => None,
        [one] => Some(format!("the program {one}")),
        several => Some(format!("{} programs", several.len())),
    }
}

fn listed(words: &[String]) -> String {
    match words.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, others)) => format!("{} and {last}", others.join(", ")),
        None => String::new(),
    }
}

/// When rules that name their first block begin, counted from this one.
pub(crate) fn begins(ctx: &QueryCtx, change: &Upgrade, counted: &str) -> Result<String, Error> {
    let Activation { version, from } = change.next;
    let ahead = from.saturating_sub(ctx.env().height);
    Ok(match block_time(ctx)?.now {
        Some(millis) => {
            let lasts = lasts(ahead.saturating_mul(millis));
            format!("Version {version} begins about {lasts} {counted}.")
        }
        None => format!("Version {version} begins at block {from}."),
    })
}

fn lasts(millis: u64) -> String {
    let minutes = millis.div_ceil(60_000).max(1);
    let (count, unit) = match minutes {
        ..90 => (minutes, "minute"),
        90..2880 => ((minutes + 30) / 60, "hour"),
        _ => ((minutes + 720) / 1440, "day"),
    };
    let more = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{more}")
}

pub(crate) fn seconds(millis: u64) -> String {
    let whole = millis / 1000;
    match millis % 1000 {
        0 => whole.to_string(),
        rest => {
            let rest = format!("{rest:03}");
            format!("{whole}.{}", rest.trim_end_matches('0'))
        }
    }
}

fn voter(ctx: &QueryCtx, key: &[u8]) -> Result<String, Error> {
    match seat_of(ctx, key)?.and_then(|seat| seat.voter) {
        Some(person) => ctx.called(person),
        None => computer(ctx, key),
    }
}

fn removing(ctx: &QueryCtx, key: &[u8]) -> Result<String, Error> {
    Ok(format!("removing {} from the network", computer(ctx, key)?))
}

pub(crate) fn first_digits(key: &[u8]) -> String {
    abi::hex(key).chars().take(8).collect()
}

pub(crate) fn computer(ctx: &QueryCtx, key: &[u8]) -> Result<String, Error> {
    if let Some(account) = account_of(ctx, key)? {
        return ctx.called(account);
    }
    let member = MEMBERS.get(ctx, &key.to_vec())?;
    let address = member.and_then(|member| member.address);
    Ok(address.unwrap_or_else(|| first_digits(key)))
}
