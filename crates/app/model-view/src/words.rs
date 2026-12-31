//! What the page says of the accounts, worded as model's Status, Limits and Unreached are read, so both
//! layouts say the same and a call that is answered draws nothing: how many are ready, and of each who it is,
//! one standing word with the limit it hit or why a call was not sent, how much is left of each limit as its
//! provider named it, and when that was read. Beside the words stand the few plain values the accounts are
//! sorted and drawn by, and when the clock alone makes one of the words another.

use limits_view::{Said, Since, moment};
use model_contract::usage::{self, FULL_IN_MILLIONTHS as FULL};
use model_contract::{
    Account, AccountStatus, Kind, Limit, Reading, SinceReading, State, Unreached, UsageWindow,
};
use serde::{Deserialize, Serialize};
use view::accounts::{Names, Principal};
use view::design::{self, Tone};

#[cfg(test)]
mod tests;

const MINUTE: u64 = 60_000;
pub(crate) const ALL_OF_IT: u32 = FULL as u32;
const ONE_PERCENT: u32 = ALL_OF_IT / 100;

/// One account as its row says it, and nothing its Status tells beside.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Told {
    pub account: Account,
    pub registration: Option<u64>,
    pub label: Option<String>,
    pub standing: Standing,
    pub usage: Usage,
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
            usage: usage_of(&status),
            left: Left::of(&status),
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
    pub back: Option<Time>,
    /// In millionths; none where that was never read.
    pub part: Option<u32>,
    pub fills: Option<Time>,
}

/// A time to come, and what is said of it: whole, and as short as fits under a tank.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Time {
    pub at: u64,
    pub said: String,
    pub short: String,
}

impl Time {
    fn of(at: u64, now: u64) -> Time {
        let is_today = design::day(at) == design::day(now);
        Time {
            at: at - at % MINUTE,
            said: moment(at, now),
            short: match is_today {
                true => design::clock(at),
                false => design::day_and_month(at),
            },
        }
    }
}

/// One limit of an account.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OneLimit {
    pub called: String,
    /// In millionths.
    pub left: u32,
    pub fills: Option<Time>,
}

impl OneLimit {
    fn is_whole(&self) -> bool {
        self.left == ALL_OF_IT
    }

    /// Which it is and when it is full again.
    pub(crate) fn named(&self) -> String {
        let limit = &self.called;
        match &self.fills {
            _ if self.is_whole() => limit.clone(),
            Some(at) => say!(limit_resets_at, limit, at = at.said),
            None => say!(limit_didnt_say_its_reset, limit),
        }
    }

    pub(crate) fn told(&self) -> String {
        let (limit, left) = (&self.called, part_left(self.left));
        match &self.fills {
            _ if self.is_whole() => say!(limit_has_left, limit, left),
            Some(at) => say!(limit_has_left_and_resets, limit, left, at = at.said),
            None => say!(limit_has_left, limit, left),
        }
    }
}

/// What was read of an account's limits.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Usage {
    /// The one that stops all its calls first, which `Left` is of.
    pub first: Option<OneLimit>,
    pub others: Vec<OneLimit>,
    /// Each that is full again since it was read, in a line of its own.
    pub past: Vec<String>,
    pub read_at: Option<String>,
}

impl Usage {
    pub(crate) fn shows_reset(&self, back: &Time) -> bool {
        let limits = self.first.iter().chain(&self.others);
        let mut resets = limits.filter(|limit| !limit.is_whole());
        resets.any(|limit| {
            limit
                .fills
                .as_ref()
                .is_some_and(|fills| fills.at == back.at)
        })
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.first.is_none() && self.others.is_empty() && self.past.is_empty()
    }
}

impl Left {
    fn of(status: &AccountStatus) -> Left {
        let now = status.as_of;
        let is_ready = status.account.state == State::Ready;
        let limited_until = status.restricted_until.filter(|_| is_ready);
        let windows = status.observations.periods.iter().map(|seen| &seen.window);
        let left = usage::left(windows, limited_until, now);
        let fills = left.and_then(|left| left.fills);
        let fills = fills.map(|at| Time::of(at, now));
        Left {
            back: limited_until.and(fills.clone()),
            part: left.map(|left| left.part),
            fills,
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
    let called = computers_view::called(node, mine);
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
    mut ways: impl Iterator<Item = &'a model_contract::sign_in::WayToAdd>,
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
        (State::Ready, Some(_)) => said(Stand::Limited, reached),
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
    usage::minutes_of(name)
        .map(limits_view::lasting)
        .or_else(|| of_a_part(name))
        .unwrap_or_else(|| name.to_owned())
}

fn of_a_part(name: &str) -> Option<String> {
    let mut lengths = ["five_hour", "seven_day"].into_iter();
    let (length, scope) = lengths.find_map(|length| {
        let scope = name.strip_prefix(length)?.strip_prefix('_')?;
        Some((part(length), scope))
    })?;
    let mut scope = scope.replace('_', " ");
    scope.get_mut(..1)?.make_ascii_uppercase();
    Some(limits_view::of_a_part(length, scope))
}

/// Every item model holds of an account's usage, with when the newest of them was read.
fn usage_of(status: &AccountStatus) -> Usage {
    let now = status.as_of;
    let periods = &status.observations.periods;
    let newest = periods.iter().max_by_key(|seen| seen.at);
    let read = newest.map(|seen| {
        let since = match status.observations.since(seen.revision) {
            SinceReading::NoChange => Since::Nothing,
            SinceReading::Used | SinceReading::UsedAndUncertain => Since::Used,
            SinceReading::Uncertain => Since::PerhapsUsed,
        };
        (seen.at, since)
    });
    let windows = periods.iter().map(|seen| &seen.window);
    let (past, mut stands): (Vec<_>, Vec<_>) =
        windows.partition(|window| usage::has_reset(window, now));
    let first = usage::fullest(stands.iter().copied(), now);
    let first = first.and_then(|first| stands.iter().position(|one| std::ptr::eq(*one, first)));
    let first = first.map(|at| stands.remove(at));
    let past = past.iter().map(|past| {
        let (limit, at) = (window(&past.name), moment(past.reset, now));
        say!(limit_was_reset_and_not_read, limit, at)
    });
    Usage {
        first: first.map(|window| one_limit(window, now)),
        others: stands
            .into_iter()
            .map(|window| one_limit(window, now))
            .collect(),
        past: past.collect(),
        read_at: Said::of(&[], read, now).read_at,
    }
}

fn one_limit(seen: &UsageWindow, now: u64) -> OneLimit {
    let left = FULL - seen.used.min(FULL);
    OneLimit {
        called: window(&seen.name),
        left: u32::try_from(left).unwrap_or(ALL_OF_IT),
        fills: (seen.reset != 0 && seen.reset != u64::MAX).then(|| Time::of(seen.reset, now)),
    }
}

/// A part in millionths as a percentage: whatever is left is told as one percent at least.
pub(crate) fn percent(part: u32) -> String {
    say!(a_percent, percent = part.div_ceil(ONE_PERCENT))
}

pub(crate) fn part_left(part: u32) -> String {
    say!(part_left, part = percent(part))
}

/// How an account stands in a few words, with what is left of it where that is known.
pub(crate) fn how_full(told: &Told) -> String {
    let stand = told.standing.stand;
    match (told.left.part, &told.left.back) {
        (Some(part), _) if stand.takes_calls() => part_left(part),
        (_, Some(back)) => {
            let back = say!(back_at, at = back.said);
            format!("{}, {back}", stand.word())
        }
        _ => stand.word().to_owned(),
    }
}

/// What the page says first, around the word it draws big, and the line under it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct First {
    pub before: String,
    pub big: String,
    pub after: String,
    pub under: Option<String>,
}

/// Stands in a sentence where the big word goes.
const BIG: &str = "\u{1}";

impl First {
    /// Of several accounts how many are ready and when the next one is; of one alone how much is left.
    pub(crate) fn of(held: &[Told]) -> First {
        match held {
            [only] => First::of_one(only),
            several => First::of_several(several),
        }
    }

    fn in_sentence(sentence: &str, big: String, under: Option<String>) -> First {
        let (before, after) = sentence.split_once(BIG).unwrap_or(("", sentence));
        First {
            before: before.trim().to_owned(),
            big,
            after: after.trim().to_owned(),
            under,
        }
    }

    fn of_one(told: &Told) -> First {
        let fills = told.left.fills.as_ref();
        let under = fills.map(|fills| say!(fills_up_again_at, at = fills.said));
        let stand = told.standing.stand;
        match told.left.part.filter(|_| !stand.is_out_of_use()) {
            Some(part) => {
                let sentence = say!(part_left, part = BIG);
                First::in_sentence(&sentence, percent(part), under)
            }
            None => First::in_sentence(BIG, stand.word().to_owned(), None),
        }
    }

    fn of_several(held: &[Told]) -> First {
        let sentence = say!(ready_of_all, ready = BIG, of = held.len());
        let under = next_back(held).map(|back| say!(next_one_is_back_at, at = back.said));
        First::in_sentence(&sentence, ready(held).to_string(), under)
    }
}

pub(crate) fn ready(held: &[Told]) -> usize {
    let stands = held.iter().map(|told| told.standing.stand);
    stands.filter(|stand| *stand == Stand::Ready).count()
}

pub(crate) fn next_back(held: &[Told]) -> Option<&Time> {
    let backs = held.iter().filter_map(|told| told.left.back.as_ref());
    backs.min_by_key(|back| back.at)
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
