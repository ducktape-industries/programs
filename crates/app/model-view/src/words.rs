//! What a Models row says of one account, from model's AccountStatus alone, so both layouts say
//! the same: its name, who added it, its standing, each usage window and how it was read. A
//! reading model does not hold is said as missing, never as zero.
use model::{AccountStatus, Kind, Observation, OriginOfReading, Reading, SinceReading, State};
use view::design::Tone;
use view::prelude::*;

#[cfg(test)]
mod tests;

const FULL: u64 = 1_000_000;

pub(crate) struct Standing {
    pub word: String,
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

pub(crate) fn title(status: &AccountStatus) -> String {
    match status.label.as_deref() {
        Some(label) if !label.is_empty() => label.to_owned(),
        _ => status.account.name.clone(),
    }
}

pub(crate) fn short(node: &[u8]) -> String {
    let bytes = node.iter().take(2);
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

pub(crate) fn provider(provider: &str) -> String {
    match provider {
        "anthropic" => "Anthropic".to_owned(),
        "openai" => "OpenAI".to_owned(),
        "google" => "Google".to_owned(),
        other => other.to_owned(),
    }
}

pub(crate) fn caption(status: &AccountStatus, me: Option<u64>) -> String {
    let account = &status.account;
    let owner = match me == Some(account.owner) {
        true => "you".to_owned(),
        false => format!("account {}", account.owner),
    };
    let added = format!("Added by {owner} · node {}", short(&account.node));
    match title(status) == account.name {
        true => added,
        false => format!("{added} · {}", account.name),
    }
}

pub(crate) fn when(at: u64, now: u64) -> String {
    match design::day(at) == design::day(now) {
        true => design::clock(at),
        false => format!("{} {}", design::day(at), design::clock(at)),
    }
}

fn refused(status: &AccountStatus) -> Option<String> {
    let until = status.refusal_until?;
    Some(match until {
        u64::MAX => "Its provider refused a call without saying how long to wait.".to_owned(),
        until => format!(
            "Its provider refused a call and said to wait until {}.",
            when(until, status.as_of)
        ),
    })
}

pub(crate) fn standing(status: &AccountStatus) -> Standing {
    let said = |word: &str, tone, note| Standing {
        word: word.to_owned(),
        tone,
        note,
    };
    match (&status.account.state, status.restricted_until) {
        (State::Waiting, _) => said("Waiting for its node", Tone::Quiet, None),
        (State::Lapsed(why), _) => said("Sign-in lapsed", Tone::Danger, Some(why.clone())),
        (State::Failed(why), _) => said(
            "Its node could not take it",
            Tone::Danger,
            Some(why.clone()),
        ),
        (State::Ready, Some(u64::MAX)) => {
            let note = "Its provider did not say when the limit ends.";
            said("Limited", Tone::Warning, Some(note.to_owned()))
        }
        (State::Ready, Some(until)) => {
            let word = format!("Limited until {}", when(until, status.as_of));
            said(&word, Tone::Warning, refused(status))
        }
        (State::Ready, None) => said("Ready", Tone::Good, refused(status)),
    }
}

pub(crate) fn tally(status: &AccountStatus) -> String {
    format!(
        "{} answered · {} limited",
        design::grouped(status.answered),
        design::grouped(status.limited)
    )
}

pub(crate) fn window(name: &str) -> String {
    match name {
        "five_hour" => "5 hours".to_owned(),
        "seven_day" => "7 days".to_owned(),
        "seven_day_opus" => "7 days, Opus".to_owned(),
        "seven_day_sonnet" => "7 days, Sonnet".to_owned(),
        "primary_window" => "Primary".to_owned(),
        "secondary_window" => "Secondary".to_owned(),
        other => other.to_owned(),
    }
}

fn percent(used: u64) -> String {
    format!("{}% used", used / (FULL / 100))
}

fn resets(reset: u64, now: u64) -> String {
    match reset {
        0 => "Reset time not told".to_owned(),
        at => format!("Resets {}", when(at, now)),
    }
}

pub(crate) fn bars(status: &AccountStatus) -> Vec<Bar> {
    let periods = status.observations.periods.iter();
    let wide = periods.filter(|seen| model::usage::account_wide(&seen.window));
    wide.map(|seen| Bar {
        window: seen.window.name.clone(),
        label: window(&seen.window.name),
        reading: percent(seen.window.used),
        share: seen.window.used as f32 / FULL as f32,
        note: resets(seen.window.reset, status.as_of),
    })
    .collect()
}

pub(crate) fn narrower(status: &AccountStatus) -> Vec<String> {
    let periods = status.observations.periods.iter();
    let narrow = periods.filter(|seen| !model::usage::account_wide(&seen.window));
    narrow
        .map(|seen| {
            format!(
                "{}: {}. {}",
                window(&seen.window.name),
                percent(seen.window.used),
                resets(seen.window.reset, status.as_of)
            )
        })
        .collect()
}

fn origin(source: OriginOfReading) -> &'static str {
    match source {
        OriginOfReading::ProviderReply => "from a call's reply",
        OriginOfReading::Direct => "asked of its provider",
        OriginOfReading::BeforeRegistrationIds => "before sign-ins were numbered",
    }
}

fn since(since: SinceReading) -> &'static str {
    match since {
        SinceReading::NoChange => "no use since",
        SinceReading::Used => "used since",
        SinceReading::Uncertain => "a call since may have used it",
        SinceReading::UsedAndUncertain => "used since, and a call may have used more",
    }
}

fn read(seen: &Observation, status: &AccountStatus) -> String {
    let words = format!(
        "read {} {} · {}",
        when(seen.at, status.as_of),
        origin(seen.source),
        since(status.observations.since(seen.revision))
    );
    match seen.disputed {
        true => format!("{words} · a later reading disagrees"),
        false => words,
    }
}

pub(crate) fn readings(status: &AccountStatus) -> Vec<String> {
    let periods = status.observations.periods.iter();
    let tails: Vec<(String, String)> = periods
        .map(|seen| (window(&seen.window.name), read(seen, status)))
        .collect();
    let same = tails.windows(2).all(|pair| pair[0].1 == pair[1].1);
    match (tails.first(), same) {
        (Some((_, tail)), true) => vec![format!("Usage {tail}")],
        _ => tails
            .iter()
            .map(|(name, tail)| format!("{name} {tail}"))
            .collect(),
    }
}

pub(crate) fn unread(status: &AccountStatus) -> String {
    let now = status.as_of;
    let account = &status.account;
    match (
        account.kind,
        &account.state,
        status.checking,
        &status.last_check,
    ) {
        (Kind::Key, ..) => "Only a subscription sign-in's usage is read.".to_owned(),
        (_, State::Lapsed(_), ..) => "Sign in again to read it.".to_owned(),
        (_, _, true, _) => "Reading it now.".to_owned(),
        (_, _, false, Some((at, Reading::Unread(why)))) => {
            format!("The read at {} failed: {why}", when(*at, now))
        }
        (_, _, false, Some((at, Reading::Windows(_)))) => {
            format!("Its provider named no usage window at {}.", when(*at, now))
        }
        (_, _, false, None) => "Not read yet.".to_owned(),
    }
}
