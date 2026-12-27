//! The settings that hold a value: how each reads, what a vote would make of it, and the vote a
//! person's own entry proposes (README).
use abi::version::Version;
use valset_contract::{Limits, Motion, QueryPolicy, Setting as Voted};
use view::prelude::*;

use crate::network::Network;
use crate::setting::Setting;

const MILLION: u64 = 1_000_000;
const MEGABYTE: u64 = 1 << 20;

#[derive(Clone, Debug, Default)]
pub struct Entries {
    pub members: TextField,
    pub seconds: TextField,
    pub run_work: TextField,
    pub run_memory: TextField,
    pub block_work: TextField,
    pub preparing_memory: TextField,
}

pub const MEMBERS: &str = "network-members";
pub const SECONDS: &str = "network-seconds";
pub const RUN_WORK: &str = "network-run-work";
pub const RUN_MEMORY: &str = "network-run-memory";
pub const BLOCK_WORK: &str = "network-block-work";
pub const PREPARING_MEMORY: &str = "network-preparing-memory";

/// An entry that is no value, and the field it stands in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong {
    pub field: &'static str,
    pub why: String,
}

/// How a setting would read once a vote passes, beside how it reads now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub setting: Setting,
    pub now: String,
    pub proposed: String,
}

/// Whether the network can vote on a value at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Votable {
    Yes,
    AfterRules,
    AfterValset,
}

fn door(is_open: bool) -> &'static str {
    match is_open {
        true => "Open to anyone",
        false => "By invite",
    }
}

fn reading(policy: QueryPolicy) -> &'static str {
    match policy {
        QueryPolicy::Signed | QueryPolicy::Open => "Anyone",
        QueryPolicy::Closed => "Only people here",
    }
}

fn reading_after(now: QueryPolicy, proposed: QueryPolicy) -> &'static str {
    match (now, proposed) {
        (QueryPolicy::Open, QueryPolicy::Signed) => "Anyone with a key",
        (QueryPolicy::Signed, QueryPolicy::Open) => "Anyone, without a key too",
        _ => reading(proposed),
    }
}

pub fn seconds(millis: u64) -> String {
    let (whole, rest) = (millis / 1000, millis % 1000);
    let decimals = format!("{rest:03}");
    match decimals.trim_end_matches('0') {
        "" => design::plural(whole, "second", "seconds"),
        decimals => format!("{whole}.{decimals} seconds"),
    }
}

fn steps(work: u64) -> String {
    format!("{} million steps", design::grouped(work / MILLION))
}

fn megabytes(bytes: u64) -> String {
    format!("{} MB", design::grouped(bytes / MEGABYTE))
}

fn limits(limits: Option<Limits>) -> String {
    let Some(limits) = limits else {
        return "None".to_owned();
    };
    format!(
        "{} and {} a run, {} a block",
        steps(limits.fuel),
        megabytes(limits.memory_bytes),
        steps(limits.block_fuel)
    )
}

/// What a list's row has room for: of the work limits, what its note is about, one run.
pub fn in_short(network: &Network, setting: Setting) -> Option<String> {
    let limits = network.values.limits.filter(|_| setting == Setting::Limits);
    match limits.and_then(|kept| kept.now) {
        Some(run) => Some(format!(
            "{}, {}",
            steps(run.fuel),
            megabytes(run.memory_bytes)
        )),
        None => stands(network, setting),
    }
}

pub fn stands(network: &Network, setting: Setting) -> Option<String> {
    let values = &network.values;
    match setting {
        Setting::Door => values.door_is_open.map(|is_open| door(is_open).to_owned()),
        Setting::Reading => Some(reading(values.reading).to_owned()),
        Setting::MostMembers => values
            .most_members
            .map(|most| design::grouped(u64::from(most))),
        Setting::BlockTime => {
            let founded_with = network.clock.block_ms;
            let now = values.block_time.map(|time| time.now);
            now.map(|now| seconds(now.unwrap_or(founded_with)))
        }
        Setting::Limits => values.limits.map(|kept| limits(kept.now)),
        Setting::Preparing => values.preparing.map(|kept| megabytes(kept.now)),
        Setting::Following | Setting::Web | Setting::Logo => None,
    }
}

pub fn coming(network: &Network, setting: Setting) -> Option<(String, u64)> {
    let values = &network.values;
    match setting {
        Setting::BlockTime => {
            let next = values.block_time?.next?;
            Some((seconds(next.millis), next.from))
        }
        Setting::Limits => {
            let next = values.limits?.next?;
            Some((limits(next.limits), next.from))
        }
        Setting::Preparing => {
            let next = values.preparing?.next?;
            Some((megabytes(next.bytes), next.from))
        }
        _ => None,
    }
}

pub fn change(network: &Network, motion: &Motion) -> Option<Change> {
    let (setting, proposed) = match motion {
        Motion::Door { open } => (Setting::Door, door(*open).to_owned()),
        Motion::Queries { policy } => {
            let after = reading_after(network.values.reading, *policy);
            (Setting::Reading, after.to_owned())
        }
        Motion::Setting(Voted::MemberCap { members }) => {
            let members = design::grouped(u64::from(*members));
            (Setting::MostMembers, members)
        }
        Motion::Setting(Voted::BlockTime { millis }) => (Setting::BlockTime, seconds(*millis)),
        Motion::Setting(Voted::Limits(kept)) => (Setting::Limits, limits(*kept)),
        Motion::Setting(Voted::PreparationMemory { bytes }) => {
            (Setting::Preparing, megabytes(*bytes))
        }
        _ => return None,
    };
    Some(Change {
        setting,
        now: stands(network, setting).unwrap_or_else(|| "Not known".to_owned()),
        proposed,
    })
}

pub fn votable(network: &Network, setting: Setting) -> Votable {
    let values = &network.values;
    let by_the_close = |needs: Version| network.rules_as_the_epoch_closes().reaches(needs as u64);
    let (is_known, has_begun) = match setting {
        Setting::MostMembers => (values.most_members.is_some(), by_the_close(Version::Growth)),
        Setting::BlockTime => (values.block_time.is_some(), by_the_close(Version::Growth)),
        Setting::Limits => (values.limits.is_some(), by_the_close(Version::Limits)),
        Setting::Preparing => (values.preparing.is_some(), by_the_close(Version::Prepared)),
        Setting::Reading => {
            let now = network.rules.in_force();
            (true, now.reaches(Version::Closed as u64))
        }
        _ => return Votable::Yes,
    };
    match (is_known, has_begun) {
        (false, _) => Votable::AfterValset,
        (true, false) => Votable::AfterRules,
        (true, true) => Votable::Yes,
    }
}

pub fn begins_with_an_epoch(setting: Setting) -> bool {
    matches!(
        setting,
        Setting::BlockTime | Setting::Limits | Setting::Preparing
    )
}

fn number(field: &TextField) -> Option<u64> {
    let text = field.text();
    let digits: String = text.trim().chars().filter(|each| *each != ',').collect();
    digits.parse().ok()
}

fn millis(field: &TextField) -> Option<u64> {
    let text = field.text();
    let (whole, decimals) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    let is_plain = decimals.len() <= 3 && decimals.chars().all(|each| each.is_ascii_digit());
    if !is_plain {
        return None;
    }
    let decimals: u64 = format!("{decimals:0<3}").parse().ok()?;
    let whole: u64 = whole.parse().ok()?;
    let millis = whole.checked_mul(1000)?.checked_add(decimals)?;
    (millis > 0).then_some(millis)
}

fn limit(
    (field, entry): (&'static str, &TextField),
    unit: u64,
    least: u64,
    name: &str,
) -> Result<u64, Wrong> {
    let least_shown = design::grouped(least / unit);
    let entered = number(entry).and_then(|entered| entered.checked_mul(unit));
    let entered = entered.filter(|entered| *entered >= least);
    entered.ok_or_else(|| Wrong {
        field,
        why: format!("{name} takes a whole number, {least_shown} or more."),
    })
}

fn entered_limits(entries: &Entries) -> Result<Limits, Wrong> {
    let least = Limits::LEAST;
    Ok(Limits {
        fuel: limit(
            (RUN_WORK, &entries.run_work),
            MILLION,
            least.fuel,
            "Work in one run",
        )?,
        memory_bytes: limit(
            (RUN_MEMORY, &entries.run_memory),
            MEGABYTE,
            least.memory_bytes,
            "Memory in one run",
        )?,
        block_fuel: limit(
            (BLOCK_WORK, &entries.block_work),
            MILLION,
            least.block_fuel,
            "Work in one block",
        )?,
    })
}

pub fn first_field(setting: Setting) -> Option<&'static str> {
    match setting {
        Setting::MostMembers => Some(MEMBERS),
        Setting::BlockTime => Some(SECONDS),
        Setting::Limits => Some(RUN_WORK),
        Setting::Preparing => Some(PREPARING_MEMORY),
        _ => None,
    }
}

pub fn entered(setting: Setting, entries: &Entries) -> Result<Option<Motion>, Wrong> {
    let wrong = |field, why: &str| Wrong {
        field,
        why: why.to_owned(),
    };
    let voted = match setting {
        Setting::MostMembers => {
            let members = number(&entries.members).and_then(|most| u32::try_from(most).ok());
            let members = members.filter(|members| *members > 0);
            let whole = || wrong(MEMBERS, "Enter a whole number of computers.");
            Voted::MemberCap {
                members: members.ok_or_else(whole)?,
            }
        }
        Setting::BlockTime => {
            let in_seconds = || wrong(SECONDS, "Enter a time in seconds, like 2 or 0.5.");
            Voted::BlockTime {
                millis: millis(&entries.seconds).ok_or_else(in_seconds)?,
            }
        }
        Setting::Limits => Voted::Limits(Some(entered_limits(entries)?)),
        Setting::Preparing => Voted::PreparationMemory {
            bytes: limit(
                (PREPARING_MEMORY, &entries.preparing_memory),
                MEGABYTE,
                MEGABYTE,
                "Memory",
            )?,
        },
        _ => return Ok(None),
    };
    Ok(Some(Motion::Setting(voted)))
}
