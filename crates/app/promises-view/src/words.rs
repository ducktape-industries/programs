//! What the promises view says of a promise, beside the sentences of its `pack/`.
use promises_contract::{Came, Counted, Measure, SECOND, Share, Stands, Tally};
use view::design;

/// How a promise stands, and how it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    pub(crate) said: String,
    pub(crate) tone: Tone,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tone {
    #[default]
    Quiet,
    Good,
    Bad,
}

pub(crate) fn quiet(said: impl Into<String>) -> Said {
    Said {
        said: said.into(),
        tone: Tone::Quiet,
    }
}

pub(crate) fn good(said: impl Into<String>) -> Said {
    Said {
        said: said.into(),
        tone: Tone::Good,
    }
}

pub(crate) fn bad(said: impl Into<String>) -> Said {
    Said {
        said: said.into(),
        tone: Tone::Bad,
    }
}

/// Who has the work on a broken promise, as far as it is read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Holder {
    Unread,
    Nobody,
    Who(String),
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn refused_of(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

pub(crate) fn proposed_by(who: &str) -> String {
    say!(proposed_by, who)
}

pub(crate) fn agreed_by(who: &str, time: u64, now: u64) -> String {
    say!(agreed_by, who, when = design::moment(time, now))
}

pub(crate) fn broken(since: u64, holder: &Holder, now: u64) -> String {
    match holder {
        Holder::Unread => broken_since(since, now),
        Holder::Nobody => say!(broken_since_nobody, since = design::moment(since, now)),
        Holder::Who(who) => say!(broken_since_who, since = design::moment(since, now), who),
    }
}

pub(crate) fn broken_since(since: u64, now: u64) -> String {
    say!(broken_since, since = design::moment(since, now))
}

pub(crate) fn kept_again(since: u64, now: u64) -> String {
    say!(kept_again_since, since = design::moment(since, now))
}

pub(crate) fn kept_until(ended: u64, now: u64) -> String {
    say!(kept_until, ended = design::moment(ended, now))
}

pub(crate) fn dropped(ended: u64, now: u64) -> String {
    say!(proposed_until, ended = design::moment(ended, now))
}

pub(crate) fn counted_since(since: u64, now: u64) -> String {
    say!(counted_since, since = design::moment(since, now))
}

pub(crate) fn last_came(time: u64, now: u64) -> String {
    say!(last_one_came, when = design::moment(time, now))
}

/// What one that was kept is called, and one that was not.
enum Kind {
    InTime,
    Done,
    AsTold,
}

fn kind(measure: &Measure) -> Kind {
    match measure {
        Measure::InTime { .. } => Kind::InTime,
        Measure::Done { .. } => Kind::Done,
        Measure::AsTold { .. } | Measure::Reported { .. } => Kind::AsTold,
    }
}

pub(crate) fn of_the_last(measure: &Measure, kept: usize, broken: usize) -> String {
    let may_fail = matches!(measure, Measure::InTime { broken, .. } if !broken.is_empty());
    match kind(measure) {
        Kind::InTime if may_fail => say!(of_the_last_that_may_fail, kept, broken),
        Kind::InTime => say!(of_the_last_in_time, kept, broken),
        Kind::Done => say!(of_the_last_done, kept, broken),
        Kind::AsTold => say!(of_the_last_told, kept, broken),
    }
}

/// What it takes for a promise to hold, or, while it is broken, to hold again.
pub(crate) fn holds_while(
    measure: &Measure,
    share: Share,
    stands: Stands,
    tally: &Tally,
) -> String {
    let Share { kept, of } = share;
    let so_far = tally.kept;
    match (stands, of) {
        (Stands::Broken, 1) => match kind(measure) {
            Kind::InTime => say!(again_at_the_next_in_time).to_owned(),
            Kind::Done => say!(again_at_the_next_done).to_owned(),
            Kind::AsTold => say!(again_at_the_next_told).to_owned(),
        },
        (Stands::Broken, _) => match kind(measure) {
            Kind::InTime => say!(again_once_in_time, kept, of, so_far),
            Kind::Done => say!(again_once_done, kept, of, so_far),
            Kind::AsTold => say!(again_once_told, kept, of, so_far),
        },
        (_, 1) => match kind(measure) {
            Kind::InTime => say!(while_each_in_time).to_owned(),
            Kind::Done => say!(while_each_done).to_owned(),
            Kind::AsTold => say!(while_each_told).to_owned(),
        },
        (_, _) => match kind(measure) {
            Kind::InTime => say!(while_share_in_time, kept, of),
            Kind::Done => say!(while_share_done, kept, of),
            Kind::AsTold => say!(while_share_told, kept, of),
        },
    }
}

pub(crate) fn takes_it(names: &[String]) -> String {
    let [first, others @ ..] = names else {
        return String::new();
    };
    let others = others
        .iter()
        .cloned()
        .reduce(|before, next| say!(then_next, before, next));
    match others {
        None => say!(first_takes_it, first),
        Some(others) => say!(first_takes_it_then, first, others),
    }
}

pub(crate) fn task(number: u32) -> String {
    say!(task_number, number)
}

pub(crate) fn broke(times: u64) -> String {
    say!(it_broke_times, times)
}

pub(crate) fn from_to(since: u64, over: Option<u64>, now: u64) -> String {
    let since = design::moment(since, now);
    match over {
        Some(over) => say!(since_to, since, over = design::moment(over, now)),
        None => say!(since_when, since),
    }
}

fn lasted(ms: u64) -> String {
    let minutes = ms / (60 * SECOND);
    match minutes {
        0 => say!(under_a_minute).to_owned(),
        1..60 => say!(minutes, minutes),
        60..1_440 => say!(hours, hours = minutes / 60),
        _ => say!(days, days = minutes / 1_440),
    }
}

/// What became of one that was not kept.
pub(crate) fn became(measure: &Measure, counted: &Counted) -> String {
    let has_a_clock = matches!(measure, Measure::InTime { .. } | Measure::Done { .. });
    let seconds = measure.seconds().filter(|_| has_a_clock);
    match (counted.came, seconds) {
        (Came::NotYet, _) => say!(late_still_waiting).to_owned(),
        (Came::Never, _) => say!(nothing_came).to_owned(),
        (Came::Off(_), _) => say!(late_then_called_off).to_owned(),
        (Came::Failed(_), _) => say!(failed).to_owned(),
        (Came::At(time), Some(seconds)) => {
            let due = counted.since.saturating_add(seconds.saturating_mul(SECOND));
            say!(late_by, how_long = lasted(time.saturating_sub(due)))
        }
        (Came::At(_), None) => say!(not_kept).to_owned(),
    }
}

pub(crate) fn passed_over(times: u64, why: &str) -> String {
    say!(passed_over, times, why = design::clause(why))
}

pub(crate) fn who_agrees(owners: &[String]) -> String {
    let named = match owners {
        [] => return say!(nobody_can_agree_yet).to_owned(),
        [one] => one.clone(),
        [others @ .., last] => say!(others_or_last, others = others.join(", "), last),
    };
    say!(owner_agrees_for_everyone, named)
}

pub(crate) fn ask(who: &str) -> String {
    say!(ask_who, who)
}

pub(crate) fn finds_the_measure(who: &str) -> String {
    say!(in_your_own_words, who)
}

const HOW: &str = as_is!(
    "Work out how it is measured: the promises program's guide says what may begin, \
    keep or break a promise, and each program's guide which announcements it makes. Choose how many of \
    the last so many have to be kept, and who takes it up when it breaks."
);

/// What an agent is asked for a new promise, with all it needs to begin.
pub(crate) fn asks_for_one(sentence: &str) -> String {
    as_is!(
        "Please propose this as a promise this workspace keeps: {sentence}\n\n{how} Send Propose, \
         then tell me here in a sentence or two what it will count, and link it.",
        how = HOW
    )
}

/// What an agent is asked where a promise is to be another.
pub(crate) fn asks_for_another(sentence: &str, over: u64, link: &str) -> String {
    as_is!(
        "Please propose a change to {link}: {sentence}\n\n{how} Send Propose with over {over}, so \
         that the one that stands goes on until an owner agrees, then tell me here in a sentence or \
         two what changes and what it costs, and link it.",
        how = HOW
    )
}
