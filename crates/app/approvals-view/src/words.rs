//! The view's words: the route that opens a request, its link, and how its parts are named.
use approvals_contract::Answered;
use store::standings::{On, Stage, Standing};
use view::accounts::Names;
use view::design::Tone;
use view::schema::Unread;

use crate::describe::{Asks, Said, Told};
use crate::send::{Over, Stands, Stop, Verb};

pub const TABS: &str = "Requests";
pub const WAITING: &str = "Waiting";
pub const HISTORY: &str = "History";
pub const NONE_WAITING: &str = "Nothing waits for you";
pub const NONE_WAITING_HINT: &str = "A request someone asks you to approve shows here.";
pub const NONE_ANSWERED: &str = "No answers yet";
pub const NONE_ANSWERED_HINT: &str = "A request you approve or decline shows here.";
pub const NO_READER: &str = "Not signed in";
pub const NO_READER_HINT: &str = "Your requests show once this app is signed in.";
pub const GONE: &str = "No such approval";
pub const GONE_HINT: &str = "This network holds no approval request by that number.";
pub const READING: &str = "Reading";
pub const READING_ANSWER: &str = "Sending";
pub const COPY_LINK: &str = "Copy link";
pub const COPIED: &str = "Copied";
pub const ARGUMENTS: &str = "Arguments";
pub const IN_FULL: &str = "In full";
pub const PAYLOAD: &str = "Its bytes";
pub const WAITS_FOR_YOU: &str = "waits for you";
pub const IN_DOUBT: &str = "Sent, but whether it applied is not known yet.";
pub const WAITS_NO_MORE: &str = "It no longer waits for you.";
pub const REQUEST: &str = "Request";
pub const CAME_FROM: &str = "Where this came from";
pub const YOUR_VOTE: &str = "Your vote";
pub const CLEAR: &str = "Clear";
pub const REVIEW: &str = "Review";
pub const DONE: &str = "Done";
pub const TRY_AGAIN: &str = "Try again";
pub const RECORD: &str = "Record it";
pub const PASS_ON: &str = "Pass on";
pub const ALREADY_RAN: &str = "Its op already ran, so it cannot be declined.";
pub const NEEDS_PRESS: &str = "The app asks you about this one itself. Press Approve again.";
pub const ONE_PRESS_EACH: &str = "The app asks you about each of these itself, one press at a time";
pub const RAN: &str = "Ran, and not recorded as answered yet";
pub const EACH_ON_ITS_OWN: &str =
    "Each request is signed on its own. One that is refused leaves the others standing.";
pub const REQUESTS: &str = "Requests";
pub const UNLIKE: &str = "Unlike the others";
pub const STILL_WAITING: &str = "Refused, and still waiting for you";
pub const NEEDS_ANOTHERS: &str = "Needs someone else’s approval, and still waiting for you";
pub const NOT_KNOWN_YET: &str = "Sent, and not known yet whether it applied";
pub const OVER: &str = "Over before your answer came, so yours changed nothing";
pub const APPROVED: &str = "approved";
pub const DECLINED: &str = "declined";
pub const PASSED_ON: &str = "passed on";
pub const NEEDS_ANOTHER: &str = "needs someone else";
pub const REFUSED: &str = "refused";
pub const OVER_ALREADY: &str = "over already";
pub const NOT_KNOWN: &str = "not known yet";
pub const WAITS_ITS_TURN: &str = "waits its turn";
pub const NEED_PRESS: &str = "waiting for your press";
pub const UNRECORDED: &str = "ran, not recorded";
pub const TODAY: &str = "Today";
pub const PICK: &str = "Nothing picked";
pub const PICK_ONE: &str = "Pick a request to read it.";
pub const PICK_OR_TICK: &str =
    "Pick a request to read it, or tick several to answer them together.";

/// What the origin's card says under its name, with how the origin stands where its own program says it
/// in words: a vote, how many agreed.
pub fn came_from(standing: Option<&Standing>) -> String {
    let stands = standing.and_then(|standing| match &standing.stage {
        Stage::Unstarted { word } | Stage::Over { word, .. } => Some(word),
        Stage::Waiting {
            on: On::Words(words),
        } => Some(words),
        Stage::Waiting { .. } | Stage::UnderWay => None,
    });
    match stands {
        Some(stands) => format!("{CAME_FROM} · {stands}"),
        None => CAME_FROM.to_owned(),
    }
}

pub fn route_of(route: &str) -> Option<u64> {
    route.trim_matches('/').parse().ok()
}

pub fn open(what: &str) -> String {
    format!("Open {what}")
}

pub fn open_origin(origin: &str) -> String {
    format!("Open {origin}, where this came from")
}

pub fn tick(count: usize, what: &str) -> String {
    match count {
        1 => format!("Tick {what}"),
        count => format!("Tick {count} alike: {what}"),
    }
}

pub fn asked_by(asker: &str) -> String {
    format!("Asked by {asker}")
}

pub fn answered_when(when: &str) -> String {
    format!("answered {when}")
}

pub fn block(height: u64) -> String {
    format!("in block {}", view::design::grouped(height))
}

pub fn alike(count: usize) -> String {
    format!("{count} alike")
}

pub fn operations(count: usize) -> String {
    match count {
        1 => "1 operation".to_owned(),
        count => format!("{count} operations"),
    }
}

pub fn together(count: usize) -> String {
    match count {
        1 => "One operation, asked as a whole.".to_owned(),
        count => format!("All {count} land together, or none of them does."),
    }
}

pub fn review_whole(asks: &Asks) -> String {
    match asks {
        Asks::One(_) => "Review in full".to_owned(),
        Asks::Several { ops, .. } => format!("Review all {}", ops.len()),
    }
}

pub fn summed(names: &Names, count: usize, said: &Said, but: Option<usize>) -> String {
    let line = said_line(names, said, but);
    match said.program() {
        Some(program) => format!("{count} × {line} · {program}"),
        None => format!("{count} × {line}"),
    }
}

pub fn operation_places(places: &[usize]) -> String {
    let named: Vec<String> = places.iter().map(|at| (at + 1).to_string()).collect();
    let runs_on = places.windows(2).all(|pair| pair[0] + 1 == pair[1]);
    match (named.as_slice(), runs_on) {
        ([one], _) => format!("Operation {one}"),
        ([first, .., last], true) => format!("Operations {first} to {last}, alike"),
        _ => format!("Operations {}, alike", named.join(", ")),
    }
}

pub fn selected(count: usize) -> String {
    format!("{count} selected")
}

pub fn verb_of(verb: Verb, count: usize) -> String {
    format!("{} {count}", verb.label())
}

pub fn sending(verb: Verb, count: usize) -> String {
    match verb {
        Verb::Approve => format!("Approving {count}"),
        Verb::Decline => format!("Declining {count}"),
        Verb::PassOn => format!("Passing {count} on"),
    }
}

pub fn progress(landed: usize, of: usize, verb: Verb) -> String {
    let done = match verb {
        Verb::Approve => APPROVED,
        Verb::Decline => DECLINED,
        Verb::PassOn => PASSED_ON,
    };
    format!("{landed} of {of} {done}")
}

pub fn tally(counts: &[(usize, &str)]) -> String {
    let some = counts.iter().filter(|(count, _)| *count > 0);
    let said: Vec<String> = some
        .map(|(count, word)| format!("{count} {word}"))
        .collect();
    said.join(", ")
}

pub fn landed(word: &str, count: usize) -> String {
    let mut letters = word.chars();
    let first: String = letters
        .next()
        .map(char::to_uppercase)
        .into_iter()
        .flatten()
        .collect();
    format!("{first}{} · {count}", letters.as_str())
}

pub fn line(names: &Names, told: &Told, but: Option<usize>) -> String {
    let mut said = told.title.clone();
    for (at, fact) in told.facts.iter().enumerate() {
        if Some(at) != but {
            said.push_str(&format!(" · {} {}", fact.label, fact.text(names)));
        }
    }
    said
}

pub fn said_line(names: &Names, said: &Said, but: Option<usize>) -> String {
    match said {
        Said::Described(told) => line(names, told, but),
        Said::Unread(raw) => raw.why.clone(),
    }
}

pub fn runs_on(program: Option<&str>, role: Option<&str>) -> Option<String> {
    match (program, role) {
        (Some(program), None) => Some(format!("on {program}")),
        (Some(program), Some(role)) => Some(format!("on {program}, which fills the {role} role")),
        (None, Some(role)) => Some(format!("on what fills the {role} role")),
        (None, None) => None,
    }
}

pub fn moment(millis: u64) -> String {
    let second = view::design::date(millis);
    match millis % 1_000 {
        0 => second,
        rest => format!("{second}.{rest:03}"),
    }
}

pub fn ran_unrecorded(why: &str) -> String {
    format!("The op ran, but your answer is not recorded: {why}")
}

pub fn stands(stands: Stands) -> (&'static str, Tone) {
    match stands {
        Stands::Refused => (REFUSED, Tone::Danger),
        Stands::NeedsAnother => (NEEDS_ANOTHER, Tone::Warning),
        Stands::NeedsPress => (NEED_PRESS, Tone::Quiet),
        Stands::Unrecorded => (UNRECORDED, Tone::Warning),
        Stands::Unknown => (NOT_KNOWN, Tone::Warning),
    }
}

pub fn approve_after(stands: Option<Stands>) -> &'static str {
    match stands {
        Some(Stands::Refused) => TRY_AGAIN,
        Some(Stands::Unrecorded) => RECORD,
        Some(Stands::NeedsAnother | Stands::NeedsPress | Stands::Unknown) | None => {
            approvals_contract::APPROVE
        }
    }
}

/// The button that hands a request to whoever its op needs.
pub fn ask(whom: &[String]) -> String {
    format!("Ask {}", whom.join(", "))
}

pub fn passed_on_by(whom: &str) -> String {
    format!("{PASSED_ON} by {whom}")
}

pub fn waits_for(whom: &[String]) -> String {
    format!("waits for {}", whom.join(", "))
}

pub fn stopped(names: &Names, stop: &Stop, asks: &Asks) -> String {
    let (Asks::Several { ops, .. }, Stands::Refused | Stands::NeedsAnother) = (asks, stop.stands)
    else {
        return stop.why.clone();
    };
    let count = ops.len();
    match stop.step.and_then(|step| ops.get(step)) {
        Some(op) => format!(
            "Refused at {}: {} None of the {count} landed.",
            said_line(names, op, None),
            stop.why
        ),
        None => format!("{} None of the {count} landed.", stop.why),
    }
}

pub fn answered_by(answered: &Answered, by: &str) -> String {
    match answered {
        Answered::Failed { why } => format!("failed for {by}: {why}"),
        Answered::Declined => format!("declined by {by}"),
        Answered::Sent => format!("sent by {by}"),
        Answered::Ran | Answered::Approved | Answered::Applied { .. } => {
            format!("approved by {by}")
        }
    }
}

pub fn over(over: &Over, called: impl Fn(u64) -> String) -> String {
    match over {
        Over::Answered { by, answered } => answered_by(answered, &called(*by)),
        Over::TakenBack { by } => format!("taken back by {}", called(*by)),
        Over::Passed { refused: None } => "the vote passed".to_owned(),
        Over::Passed { refused: Some(why) } => {
            format!("the vote passed, and its op was refused: {why}")
        }
    }
}

pub fn refused_after_the_vote(why: &str) -> String {
    format!("The vote passed, and the network refused it: {why}")
}

pub fn approves(answered: &Answered) -> bool {
    match answered {
        Answered::Ran | Answered::Approved | Answered::Applied { .. } => true,
        Answered::Sent | Answered::Failed { .. } | Answered::Declined => false,
    }
}

pub fn answers(answered: &Answered, count: usize) -> (String, Tone) {
    let (word, tone) = self::answered(answered);
    match count {
        1 => (word.to_owned(), tone),
        count => (format!("{count} {}", word.to_lowercase()), tone),
    }
}

pub fn answered(answered: &Answered) -> (&'static str, Tone) {
    match answered {
        Answered::Ran => ("Approved", Tone::Good),
        Answered::Approved => ("Approved", Tone::Good),
        Answered::Declined => ("Declined", Tone::Danger),
        Answered::Sent => ("Sent", Tone::Quiet),
        Answered::Applied { .. } => ("Applied", Tone::Good),
        Answered::Failed { .. } => ("Failed", Tone::Danger),
    }
}

pub fn role_unbound(role: &str) -> String {
    format!("No program fills the {role} role on this network.")
}

pub fn bytes_of(len: u64, preview: &str) -> String {
    format!("{len} bytes: {preview}")
}

pub fn unread(unread: &Unread) -> String {
    match unread {
        Unread::Refused(refused) => view::design::sentence(refused),
        Unread::NoProgram => "No program runs under the name the op names.".to_owned(),
        Unread::NoCode => "The op's program's code is not held where this app reads.".to_owned(),
        Unread::NoSchema | Unread::BadSchema => {
            "The op's program does not say how its ops read.".to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_a_request_number_and_anything_else_opens_none() {
        assert_eq!(route_of("/7"), Some(7));
        assert_eq!(route_of("7"), Some(7));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("waiting/7"), None);
    }

    #[test]
    fn operations_are_named_by_their_places_in_the_request() {
        assert_eq!(operation_places(&[14]), "Operation 15");
        assert_eq!(operation_places(&[0, 1, 2]), "Operations 1 to 3, alike");
        assert_eq!(operation_places(&[0, 2]), "Operations 1, 3, alike");
    }

    #[test]
    fn a_tally_says_only_what_there_is() {
        assert_eq!(
            tally(&[(15, APPROVED), (0, DECLINED), (1, REFUSED)]),
            "15 approved, 1 refused"
        );
        assert_eq!(landed(APPROVED, 15), "Approved · 15");
    }

    #[test]
    fn an_op_is_told_with_the_program_it_runs_on_and_the_role_it_is_voted_for() {
        assert_eq!(runs_on(Some("halo"), None).as_deref(), Some("on halo"));
        let voted = runs_on(Some("halo"), Some("lanes"));
        assert_eq!(
            voted.as_deref(),
            Some("on halo, which fills the lanes role")
        );
        let unbound = runs_on(None, Some("lanes"));
        assert_eq!(unbound.as_deref(), Some("on what fills the lanes role"));
        assert_eq!(runs_on(None, None), None);
    }

    #[test]
    fn a_time_is_told_to_all_the_op_holds_of_it() {
        assert_eq!(moment(0), "1 Jan 1970, 00:00:00");
        assert_eq!(moment(61_007), "1 Jan 1970, 00:01:01.007");
    }
}
