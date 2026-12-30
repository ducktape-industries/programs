//! What a Models row says of one account, worded as model's Status, Limits and Unreached are read, so
//! both layouts say the same and a call it answers draws nothing: who it is, one standing word with the
//! limit it hit or why a call was not sent, each usage item as its provider named it, and when read.
//! Beside the words stand the few plain values the page is sorted by, and when the clock alone makes
//! one of the words another.

use model_contract::usage::{self, has_reset};
use model_contract::{
    Account, AccountStatus, Kind, Limit, Reading, SinceReading, State, Unreached,
};
use serde::{Deserialize, Serialize};
use view::accounts::{Names, Principal};
use view::design::Tone;
use view::prelude::*;

#[cfg(test)]
mod tests;

const FULL: u64 = 1_000_000;

const MINUTE: u64 = 60_000;

/// Beyond it a day and its month alone could be another year's.
const NAMES_ITS_DAY_ALONE: u64 = 300 * 24 * 60 * MINUTE;

/// One account as its row says it, and nothing its Status tells beside.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub account: Account,
    pub registration: Option<u64>,
    pub label: Option<String>,
    pub standing: Standing,
    pub bars: Vec<Bar>,
    /// Each item that was reset since it was read, a line of its own: what is left of it nobody knows.
    pub past: Vec<String>,
    pub read_at: Option<String>,
    pub unread: String,
    pub is_read_again_by_asking: bool,
    pub left: Left,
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
            past: past(&status),
            left: Left::of(&status),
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
    pub stand: Stand,
    pub note: Option<String>,
}

/// How an account stands, in the order the page counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Stand {
    Ready,
    Limited,
    NotReached,
    Waiting,
    SignedOut,
    KeyRefused,
    Refused,
    NotRunning,
}

impl Stand {
    pub(crate) const ALL: [Stand; 8] = [
        Stand::Ready,
        Stand::Limited,
        Stand::NotReached,
        Stand::Waiting,
        Stand::SignedOut,
        Stand::KeyRefused,
        Stand::Refused,
        Stand::NotRunning,
    ];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Stand::Ready => say!(ready),
            Stand::Limited => say!(limited),
            Stand::NotReached => say!(not_reached),
            Stand::Waiting => say!(waiting),
            Stand::SignedOut => say!(signed_out),
            Stand::KeyRefused => say!(key_refused),
            Stand::Refused => say!(refused),
            Stand::NotRunning => say!(not_running),
        }
    }

    pub(crate) fn tone(self) -> Tone {
        match self {
            Stand::Ready => Tone::Good,
            Stand::Limited | Stand::NotReached => Tone::Warning,
            Stand::Waiting => Tone::Quiet,
            Stand::SignedOut | Stand::KeyRefused | Stand::Refused | Stand::NotRunning => {
                Tone::Danger
            }
        }
    }

    pub(crate) fn slug(self) -> &'static str {
        match self {
            Stand::Ready => "ready",
            Stand::Limited => "limited",
            Stand::NotReached => "not_reached",
            Stand::Waiting => "waiting",
            Stand::SignedOut => "signed_out",
            Stand::KeyRefused => "key_refused",
            Stand::Refused => "refused",
            Stand::NotRunning => "not_running",
        }
    }

    /// Calls go to it, whether the last one reached its provider or not.
    pub(crate) fn takes_calls(self) -> bool {
        matches!(self, Stand::Ready | Stand::NotReached)
    }

    /// It answers nothing until somebody mends it.
    pub(crate) fn is_out_of_use(self) -> bool {
        self.tone() == Tone::Danger
    }
}

/// What the page sorts an account by, as model itself counts it (`usage::left`). Its times are whole
/// minutes, as the words beside them say them, so a provider that counts its reset from each answer moves
/// nothing here.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Left {
    /// When it takes calls again, where it is limited and its provider said until when.
    pub back: Option<Back>,
    /// In millionths; none where that was never read.
    pub part: Option<u32>,
    pub fills: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Back {
    pub at: u64,
    pub said: String,
}

impl Left {
    fn of(status: &AccountStatus) -> Left {
        let now = status.as_of;
        let minute = |at: u64| at - at % MINUTE;
        let is_ready = status.account.state == State::Ready;
        let limited_until = status.restricted_until.filter(|_| is_ready);
        let windows = status.observations.periods.iter().map(|seen| &seen.window);
        let left = usage::left(windows, limited_until, now);
        let fills = left.and_then(|left| left.fills);
        let back = limited_until.and(fills).map(|at| Back {
            at: minute(at),
            said: moment(at, now),
        });
        Left {
            back,
            part: left.map(|left| left.part),
            fills: fills.map(minute),
        }
    }
}

/// The soonest time, a whole minute, after which a word said of `status` is another though nothing is
/// written: a limit ends, or an item is reset.
pub(crate) fn turns_at(status: &AccountStatus) -> Option<u64> {
    let resets = status.observations.periods.iter();
    let resets = resets.map(|seen| seen.window.reset);
    let ends = [status.restricted_until, status.refusal_until];
    let times = ends.into_iter().flatten().chain(resets);
    let to_come = times.filter(|at| *at > status.as_of && *at < u64::MAX);
    to_come
        .min()
        .map(|at| at.div_ceil(MINUTE).saturating_mul(MINUTE))
}

/// `at` as the reader's day and clock time, its year only where the day alone could be another's.
fn moment(at: u64, now: u64) -> String {
    let is_today = design::day(at) == design::day(now);
    match is_today || at.abs_diff(now) > NAMES_ITS_DAY_ALONE {
        true => design::moment(at, now),
        false => format!("{} {}", design::day_and_month(at), design::clock(at)),
    }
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

pub(crate) fn node(
    node: &[u8],
    owner: Option<&str>,
    mine: bool,
    here: bool,
) -> (String, Option<String>) {
    let called = hosting_view::called(node, mine);
    let (title, keyed) = match (mine, owner) {
        (true, _) => (say!(your_node).to_owned(), true),
        (false, Some(owner)) => (say!(owner_s_node, owner), true),
        (false, None) => (called.clone(), false),
    };
    let key = keyed.then_some(called);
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

pub(crate) fn added_by(owner: u64, me: Option<u64>, names: &Names) -> String {
    if me == Some(owner) {
        return say!(added_by_you).to_owned();
    }
    match names.name(&Principal::Account(owner)) {
        Some(name) => say!(added_by_name, name),
        None => say!(added_by_another_account).to_owned(),
    }
}

fn said(stand: Stand, note: Option<String>) -> Standing {
    Standing { stand, note }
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
            as_of = moment(until, status.as_of)
        ),
    })
}

fn unsent(status: &AccountStatus, unreached: &Unreached) -> String {
    let at = moment(unreached.at, status.as_of);
    say!(call_at_at_was_not, at, why = unreached.why)
}

fn standing(
    status: &AccountStatus,
    limit: Option<&Limit>,
    unreached: Option<&Unreached>,
) -> Standing {
    let reached = reached(limit);
    let (lapsed, why_lapsed) = match status.account.kind {
        Kind::Grant => (Stand::SignedOut, say!(its_provider_no_longer_takes)),
        Kind::Key => (Stand::KeyRefused, say!(its_provider_no_longer_takes_this)),
        Kind::None => (Stand::Refused, say!(its_provider_asks_for_key)),
    };
    match (&status.account.state, status.restricted_until) {
        (State::Waiting, _) => said(
            Stand::Waiting,
            Some(say!(its_node_hasnt_taken_it).to_owned()),
        ),
        (State::Lapsed(_), _) => said(lapsed, Some(why_lapsed.to_owned())),
        (State::Failed(why), _) => said(Stand::NotRunning, Some(why.clone())),
        (State::Ready, Some(u64::MAX)) => {
            let note = joined(reached, say!(its_provider_didnt_say_until).to_owned());
            said(Stand::Limited, Some(note))
        }
        (State::Ready, Some(until)) if on_a_bar(status, until) => said(Stand::Limited, reached),
        (State::Ready, Some(until)) => {
            let until = say!(until_as_of, as_of = moment(until, status.as_of));
            said(Stand::Limited, Some(joined(reached, until)))
        }
        (State::Ready, None) => match unreached {
            Some(last) => said(Stand::NotReached, Some(unsent(status, last))),
            None => said(Stand::Ready, turned_away(status)),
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
        other => model_contract::usage::minutes_of(other)
            .map(lasting)
            .or_else(|| of_a_part(other))
            .unwrap_or_else(|| other.to_owned()),
    }
}

fn of_a_part(name: &str) -> Option<String> {
    let mut lengths = ["five_hour", "seven_day"].into_iter();
    let (length, scope) = lengths.find_map(|length| {
        let scope = name.strip_prefix(length)?.strip_prefix('_')?;
        Some((part(length), scope))
    })?;
    let mut scope = scope.replace('_', " ");
    scope.get_mut(..1)?.make_ascii_uppercase();
    Some(say!(length_of_scope, length, scope))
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
        at => say!(resets_now, now = moment(at, now)),
    }
}

fn past(status: &AccountStatus) -> Vec<String> {
    let now = status.as_of;
    let windows = status.observations.periods.iter().map(|seen| &seen.window);
    windows
        .filter(|window| has_reset(window, now))
        .map(|past| {
            say!(
                item_was_used_and_reset,
                item = window(&past.name),
                used = percent(past.used),
                at = moment(past.reset, now)
            )
        })
        .collect()
}

fn bars(status: &AccountStatus) -> Vec<Bar> {
    let periods = status.observations.periods.iter();
    periods
        .filter(|seen| !has_reset(&seen.window, status.as_of))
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
    let at = moment(seen.at, status.as_of);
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
            say!(read_at_now_failed, now = moment(*at, now))
        }
        (_, _, false, Some((at, Reading::Windows(_)))) => {
            say!(its_provider_gave_no_usage, now = moment(*at, now))
        }
        (_, _, false, None) => say!(not_read_yet).to_owned(),
    }
}
