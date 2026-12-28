//! What a Models row says of one account, worded as model's Status, Limits and Unreached are read, so
//! both layouts say the same and a call it answers draws nothing: who it is, one standing word with the
//! limit it hit or why a call was not sent, each usage item as its provider named it, and when read.

use model_contract::{
    Account, AccountStatus, Kind, Limit, Reading, SinceReading, State, Unreached,
};
use view::accounts::{Names, Principal};
use view::design::Tone;
use view::prelude::*;

#[cfg(test)]
mod tests;

const FULL: u64 = 1_000_000;

/// One account as its row says it, and nothing its Status tells beside.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub account: Account,
    pub registration: Option<u64>,
    pub label: Option<String>,
    pub standing: Standing,
    pub bars: Vec<Bar>,
    pub read_at: Option<String>,
    pub unread: String,
    pub is_read_again_by_asking: bool,
}

impl Told {
    pub(crate) fn of(
        status: AccountStatus,
        limit: Option<&Limit>,
        unreached: Option<&Unreached>,
    ) -> Told {
        Told {
            standing: standing(&status, limit, unreached),
            bars: bars(&status),
            read_at: read_at(&status),
            unread: unread(&status),
            is_read_again_by_asking: has_failed_to_read(&status),
            account: status.account,
            registration: status.registration,
            label: status.label,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Standing {
    pub word: &'static str,
    pub tone: Tone,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bar {
    pub window: String,
    pub label: String,
    pub reading: String,
    pub share: f32,
    pub note: String,
}

pub(crate) fn title(told: &Told) -> String {
    match told.label.as_deref() {
        Some(label) if !label.is_empty() => label.to_owned(),
        _ => told.account.name.clone(),
    }
}

pub(crate) fn key_name(told: &Told) -> Option<&str> {
    let name = told.account.name.as_str();
    (title(told) != name).then_some(name)
}

pub(crate) fn short(node: &[u8]) -> String {
    let bytes = node.iter().take(2);
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn node(
    node: &[u8],
    owner: Option<&str>,
    mine: bool,
    here: bool,
) -> (String, Option<String>) {
    let short = short(node);
    let (title, keyed) = match (mine, owner) {
        (true, _) => (say!(your_node).to_owned(), true),
        (false, Some(owner)) => (say!(owner_s_node, owner), true),
        (false, None) => (short.clone(), false),
    };
    let key = keyed.then_some(short);
    let this = here.then(|| say!(this_apps_node).to_owned());
    let note: Vec<String> = key.into_iter().chain(this).collect();
    (title, (!note.is_empty()).then(|| note.join(" · ")))
}

pub(crate) fn provider<'a>(
    provider: &str,
    mut ways: impl Iterator<Item = &'a model_contract::sign_in::Offered>,
) -> String {
    let offered = ways.find(|offered| offered.provider == provider);
    offered.map_or_else(
        || provider.to_owned(),
        |offered| offered.provider_name.clone(),
    )
}

pub(crate) fn added_by(told: &Told, me: Option<u64>, names: &Names) -> String {
    let owner = told.account.owner;
    if me == Some(owner) {
        return say!(added_by_you).to_owned();
    }
    match names.name(&Principal::Account(owner)) {
        Some(name) => say!(added_by_name, name),
        None => say!(added_by_another_account).to_owned(),
    }
}

fn said(word: &'static str, tone: Tone, note: Option<String>) -> Standing {
    Standing { word, tone, note }
}

fn on_a_bar(status: &AccountStatus, until: u64) -> bool {
    let periods = status.observations.periods.iter();
    periods
        .map(|seen| seen.window.reset)
        .any(|reset| reset == until)
}

fn reached(limit: Option<&Limit>) -> Option<String> {
    let item = limit?.item.as_deref()?;
    Some(say!(item_limit_reached, item = window(item)))
}

fn joined(reached: Option<String>, rest: String) -> String {
    match reached {
        Some(reached) => format!("{reached} · {rest}"),
        None => rest,
    }
}

fn turned_away(status: &AccountStatus) -> Option<String> {
    Some(match status.refusal_until? {
        u64::MAX => say!(its_provider_turned_call_away).to_owned(),
        until => say!(
            its_provider_asked_to_wait,
            as_of = design::moment(until, status.as_of)
        ),
    })
}

fn unsent(status: &AccountStatus, unreached: &Unreached) -> String {
    let at = design::moment(unreached.at, status.as_of);
    say!(call_at_at_was_not, at, why = unreached.why)
}

fn standing(
    status: &AccountStatus,
    limit: Option<&Limit>,
    unreached: Option<&Unreached>,
) -> Standing {
    let reached = reached(limit);
    let (lapsed, why_lapsed) = match status.account.kind {
        Kind::Grant => (say!(signed_out), say!(its_provider_no_longer_takes)),
        Kind::Key => (say!(key_refused), say!(its_provider_no_longer_takes_this)),
        Kind::None => (say!(refused), say!(its_provider_asks_for_key)),
    };
    match (&status.account.state, status.restricted_until) {
        (State::Waiting, _) => said(
            say!(waiting),
            Tone::Quiet,
            Some(say!(its_node_hasnt_taken_it).to_owned()),
        ),
        (State::Lapsed(_), _) => said(lapsed, Tone::Danger, Some(why_lapsed.to_owned())),
        (State::Failed(why), _) => said(say!(not_running), Tone::Danger, Some(why.clone())),
        (State::Ready, Some(u64::MAX)) => {
            let note = joined(reached, say!(its_provider_didnt_say_until).to_owned());
            said(say!(limited), Tone::Warning, Some(note))
        }
        (State::Ready, Some(until)) if on_a_bar(status, until) => {
            said(say!(limited), Tone::Warning, reached)
        }
        (State::Ready, Some(until)) => {
            let note = joined(
                reached,
                say!(until_as_of, as_of = design::moment(until, status.as_of)),
            );
            said(say!(limited), Tone::Warning, Some(note))
        }
        (State::Ready, None) => match unreached {
            Some(last) => said(say!(not_reached), Tone::Warning, Some(unsent(status, last))),
            None => said(say!(ready), Tone::Good, turned_away(status)),
        },
    }
}

pub(crate) fn window(name: &str) -> String {
    let parts: Vec<String> = name.split(['/', '.']).map(part).collect();
    parts.join(" · ")
}

fn part(name: &str) -> String {
    match name {
        "five_hour" => say!(n5_hours).to_owned(),
        "seven_day" => say!(n7_days).to_owned(),
        "seven_day_opus" => say!(n7_days_opus).to_owned(),
        "seven_day_sonnet" => say!(n7_days_sonnet).to_owned(),
        other => model_contract::usage::minutes_of(other).map_or_else(|| other.to_owned(), lasting),
    }
}

fn lasting(minutes: u64) -> String {
    let (count, one, many) = match minutes {
        minutes if minutes.is_multiple_of(24 * 60) => (minutes / (24 * 60), "day", "days"),
        minutes if minutes.is_multiple_of(60) => (minutes / 60, "hour", "hours"),
        minutes => (minutes, "minute", "minutes"),
    };
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

fn percent(used: u64) -> String {
    say!(used_used, used = used / (FULL / 100))
}

fn resets(reset: u64, now: u64) -> String {
    match reset {
        0 => say!(reset_time_not_told).to_owned(),
        at if at <= now => say!(reset_now_not_read_since, now = design::moment(at, now)),
        at => say!(resets_now, now = design::moment(at, now)),
    }
}

fn bars(status: &AccountStatus) -> Vec<Bar> {
    let periods = status.observations.periods.iter();
    periods
        .map(|seen| Bar {
            window: seen.window.name.clone(),
            label: window(&seen.window.name),
            reading: percent(seen.window.used),
            share: seen.window.used.min(FULL) as f32 / FULL as f32,
            note: resets(seen.window.reset, status.as_of),
        })
        .collect()
}

fn read_at(status: &AccountStatus) -> Option<String> {
    let periods = status.observations.periods.iter();
    let seen = periods.max_by_key(|seen| seen.at)?;
    let at = design::moment(seen.at, status.as_of);
    Some(match status.observations.since(seen.revision) {
        SinceReading::NoChange => say!(as_of_at, at),
        SinceReading::Used | SinceReading::UsedAndUncertain => say!(as_of_at_used_since, at),
        SinceReading::Uncertain => say!(as_of_at_may_have, at),
    })
}

/// Who can make an account that is out of use answer again, told to everyone else.
pub(crate) fn mended_by(told: &Told, names: &Names) -> Option<String> {
    let owner = names.name(&Principal::Account(told.account.owner));
    let owner = owner.unwrap_or(say!(account_that_added_it));
    match told.account.kind {
        Kind::Grant => Some(say!(owner_can_sign_it_in, owner)),
        Kind::Key => Some(say!(owner_can_give_it_new, owner)),
        Kind::None => None,
    }
}

pub(crate) fn is_out_of_use(told: &Told) -> bool {
    matches!(told.account.state, State::Lapsed(_) | State::Failed(_))
}

/// model asks a provider for the usage of a subscription sign-in that is in use, and of no other.
fn has_failed_to_read(status: &AccountStatus) -> bool {
    let account = &status.account;
    let is_asked_for = account.kind == Kind::Grant && account.state == State::Ready;
    let failed = matches!(status.last_check, Some((_, Reading::Unread(_))));
    is_asked_for && failed && !status.checking
}

fn unread(status: &AccountStatus) -> String {
    let now = status.as_of;
    let account = &status.account;
    match (
        account.kind,
        &account.state,
        status.checking,
        &status.last_check,
    ) {
        (Kind::Key, ..) => say!(usage_is_read_only_for).to_owned(),
        (_, State::Lapsed(_), ..) => say!(sign_in_again_to_read).to_owned(),
        (_, _, true, _) => say!(reading_it_now).to_owned(),
        (_, _, false, Some((at, Reading::Unread(_)))) => {
            say!(read_at_now_failed, now = design::moment(*at, now))
        }
        (_, _, false, Some((at, Reading::Windows(_)))) => {
            say!(its_provider_gave_no_usage, now = design::moment(*at, now))
        }
        (_, _, false, None) => say!(not_read_yet).to_owned(),
    }
}
