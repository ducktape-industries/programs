//! The view's words: the route that opens a request, its link, and how its parts are named.
use approvals_contract::{Response, ended};
use store::standings::{On, Stage, Standing};
use view::accounts::{Names, Principal};
use view::design::Tone;
use view::schema::Unread;

use crate::describe::{Asks, Said, Told};
use crate::send::{Over, Stands, Stop, Verb};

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
        Some(stands) => format!("{} · {stands}", say!(where_this_came_from)),
        None => say!(where_this_came_from).to_owned(),
    }
}

pub fn route_of(route: &str) -> Option<u64> {
    route.trim_matches('/').parse().ok()
}

pub fn open(what: &str) -> String {
    say!(open_what, what)
}

pub fn open_origin(origin: &str) -> String {
    say!(open_origin_where_this_came, origin)
}

pub fn tick(count: usize, what: &str) -> String {
    match count {
        1 => say!(tick_what, what),
        count => say!(tick_count_alike_what, count, what),
    }
}

pub fn byline(names: &Names, sender: u64) -> String {
    let who = Principal::Account(sender);
    let name = names.spoken(&who);
    match names.program(&who) {
        Some(_) => say!(sent_by_app, app = name),
        None => say!(asked_by_asker, asker = name),
    }
}

pub fn answered_when(answered: &Response, when: Option<&str>) -> Option<String> {
    match (answered, when) {
        (Response::Applied { .. }, Some(when)) => Some(say!(done_without_asking_you_when, when)),
        (Response::Applied { .. }, None) => Some(say!(done_without_asking_you).to_owned()),
        (Response::Failed { .. }, Some(when)) => Some(say!(refused_when, when)),
        (_, Some(when)) => Some(say!(answered_when, when)),
        (_, None) => None,
    }
}

pub fn alike(count: usize) -> String {
    say!(count_alike, count)
}

pub fn operations(count: usize) -> String {
    match count {
        1 => say!(n1_operation).to_owned(),
        count => say!(count_operations, count),
    }
}

pub fn together(count: usize) -> String {
    match count {
        1 => say!(one_operation_asked_as_whole).to_owned(),
        count => say!(all_count_go_through_together, count),
    }
}

pub fn summed(names: &Names, count: Option<usize>, said: &Said, but: Option<usize>) -> String {
    let line = said_line(names, said, but);
    let line = match said.program() {
        Some(program) => format!("{line} · {program}"),
        None => line,
    };
    match count {
        Some(count) => format!("{count} × {line}"),
        None => line,
    }
}

pub fn operation_places(places: &[usize]) -> String {
    let named: Vec<String> = places.iter().map(|at| (at + 1).to_string()).collect();
    let runs_on = places.windows(2).all(|pair| pair[0] + 1 == pair[1]);
    match (named.as_slice(), runs_on) {
        ([one], _) => say!(operation_one, one),
        ([first, .., last], true) => say!(operations_first_to_last_alike, first, last),
        _ => say!(operations_named_alike, named = named.join(", ")),
    }
}

pub fn selected(count: usize) -> String {
    say!(count_selected, count)
}

pub fn verb_of(verb: Verb, count: usize) -> String {
    format!("{} {count}", verb.label())
}

pub fn sending(verb: Verb, count: usize) -> String {
    match verb {
        Verb::Approve => say!(approving_count, count),
        Verb::Decline => say!(declining_count, count),
        Verb::PassOn => say!(passing_count_on, count),
    }
}

pub fn progress(landed: usize, of: usize, verb: Verb) -> String {
    match verb {
        Verb::Approve => say!(landed_of_all_approved, landed, all = of),
        Verb::Decline => say!(landed_of_all_declined, landed, all = of),
        Verb::PassOn => say!(landed_of_all_passed_on, landed, all = of),
    }
}

pub fn tally(counts: &[(usize, &str)]) -> String {
    let some = counts.iter().filter(|(count, _)| *count > 0);
    let said: Vec<String> = some
        .map(|(count, word)| say!(count_that_stand_so, count, stand = word))
        .collect();
    said.join(", ")
}

pub fn landed(verb: Verb, count: usize) -> String {
    match verb {
        Verb::Approve => say!(approved_and_count, count),
        Verb::Decline => say!(declined_and_count, count),
        Verb::PassOn => say!(passed_on_and_count, count),
    }
}

pub fn line(names: &Names, told: &Told, but: Option<usize>) -> String {
    let mut said = told.title.clone();
    for (at, fact) in told.facts.iter().enumerate() {
        if Some(at) != but {
            said.push_str(&format!(" · {} {}", fact.label, fact.summary(names)));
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
        (Some(program), None) => Some(say!(on_program, program)),
        (Some(program), Some(role)) => Some(say!(on_program_which_fills_role, program, role)),
        (None, Some(role)) => Some(say!(on_what_fills_role_role, role)),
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
    say!(op_ran_but_your_answer, why)
}

pub fn stands(stands: Stands) -> (&'static str, Tone) {
    match stands {
        Stands::Refused => (say!(refused_in_text), Tone::Danger),
        Stands::NeedsAnother => (say!(needs_someone_else), Tone::Warning),
        Stands::NeedsPress => (say!(waiting_for_your_press), Tone::Quiet),
        Stands::Unrecorded => (say!(ran_not_recorded), Tone::Warning),
        Stands::Unknown => (say!(not_known_yet), Tone::Warning),
    }
}

/// What a button that sends `label` reads as: approvals names its own answers in English, and a word
/// of anybody else's stands as they wrote it.
pub fn answer(label: &str) -> String {
    match label {
        approvals_contract::APPROVE => say!(approve).to_owned(),
        approvals_contract::DECLINE => say!(decline).to_owned(),
        approvals_contract::WITHDRAW => say!(withdraw).to_owned(),
        theirs => theirs.to_owned(),
    }
}

/// What a request that ended reads as, where approvals names that in English too.
pub fn ended_as(word: &str) -> String {
    match word {
        ended::APPROVED => say!(approved).to_owned(),
        ended::DECLINED => say!(declined).to_owned(),
        ended::PASSED => say!(passed).to_owned(),
        ended::REFUSED => say!(refused).to_owned(),
        ended::ANSWERED => say!(answered).to_owned(),
        ended::WITHDRAWN => say!(withdrawn).to_owned(),
        ended::DONE => say!(done).to_owned(),
        theirs => theirs.to_owned(),
    }
}

pub fn approve_after(stands: Option<Stands>) -> &'static str {
    match stands {
        Some(Stands::Refused) => say!(try_again),
        Some(Stands::Unrecorded) => say!(record_it),
        Some(Stands::NeedsAnother | Stands::NeedsPress | Stands::Unknown) | None => say!(approve),
    }
}

pub fn always_approve(who: &str) -> String {
    say!(always_approve_whos_requests, who)
}

pub fn asks_no_more(who: &str) -> String {
    say!(whos_requests_go_through_from_now_on, who)
}

/// The button that hands a request to whoever its op needs.
pub fn ask(whom: &[String]) -> String {
    say!(ask_whom, whom = whom.join(", "))
}

pub fn passed_on_by(whom: &str) -> String {
    say!(passed_on_by_whom, whom)
}

pub fn waits_for(whom: &[String]) -> String {
    say!(waits_for_whom, whom = whom.join(", "))
}

pub fn stopped(names: &Names, stop: &Stop, asks: &Asks) -> String {
    let (Asks::Several { ops, .. }, Stands::Refused | Stands::NeedsAnother) = (asks, stop.stands)
    else {
        return stop.why.clone();
    };
    let count = ops.len();
    match stop.step.and_then(|step| ops.get(step)) {
        Some(op) => say!(
            refused_at_op_why_none,
            op = said_line(names, op, None),
            why = stop.why,
            count
        ),
        None => say!(why_none_of_count_landed, why = stop.why, count),
    }
}

pub fn answered_by(answered: &Response, by: &str) -> String {
    match answered {
        Response::Failed { why } => say!(refused_without_asking_by, by, why),
        Response::Declined => say!(declined_by_by, by),
        Response::Decided { .. } | Response::Said { .. } | Response::Wrote { .. } => {
            say!(answered_by_by, by)
        }
        Response::Cleared => say!(cleared_by_by, by),
        Response::Sent => say!(sent_by_by, by),
        Response::Ran | Response::Approved => say!(approved_by_by, by),
        Response::Applied { .. } => say!(done_without_asking_by, by),
    }
}

pub fn over(over: &Over, called: impl Fn(u64) -> String) -> String {
    match over {
        Over::Answered { by, answered } => answered_by(answered, &called(*by)),
        Over::TakenBack { by } => say!(taken_back_by_by, by = called(*by)),
        Over::Passed { refused: None } => say!(vote_passed).to_owned(),
        Over::Passed { refused: Some(why) } => {
            say!(vote_passed_and_its_op, why)
        }
    }
}

pub fn refused_after_the_vote(why: &str) -> String {
    say!(vote_passed_and_network_refused, why)
}

/// Whether what was asked went through, signed by the one asked or done for them unasked.
pub fn went_through(answered: &Response) -> bool {
    is_signed(answered) || matches!(answered, Response::Applied { .. })
}

/// Whether the one asked approved it themselves.
pub fn is_signed(answered: &Response) -> bool {
    matches!(answered, Response::Ran | Response::Approved)
}

pub fn answers(answered: &Response, count: usize) -> (String, Tone) {
    let (word, tone) = self::answered(answered);
    let words = match (count, answered) {
        (1, _)
        | (
            _,
            Response::Decided { .. }
            | Response::Said { .. }
            | Response::Wrote { .. }
            | Response::Cleared,
        ) => word.to_owned(),
        (count, Response::Ran | Response::Approved) => say!(count_approved, count),
        (count, Response::Declined) => say!(count_declined, count),
        (count, Response::Sent) => say!(count_sent, count),
        (count, Response::Applied { .. }) => say!(count_done, count),
        (count, Response::Failed { .. }) => say!(count_refused, count),
    };
    (words, tone)
}

pub fn answered(answered: &Response) -> (&'static str, Tone) {
    match answered {
        Response::Ran => (say!(approved), Tone::Good),
        Response::Approved => (say!(approved), Tone::Good),
        Response::Declined => (say!(declined), Tone::Danger),
        Response::Sent => (say!(sent), Tone::Quiet),
        Response::Cleared => (say!(cleared), Tone::Quiet),
        Response::Decided { .. } | Response::Said { .. } | Response::Wrote { .. } => {
            (say!(answered), Tone::Quiet)
        }
        Response::Applied { .. } => (say!(done), Tone::Good),
        Response::Failed { .. } => (say!(refused), Tone::Danger),
    }
}

pub fn role_unbound(role: &str) -> String {
    say!(no_program_fills_role_role, role)
}

pub fn bytes_of(len: u64, preview: &str) -> String {
    say!(bytes_and_preview, bytes = len, preview)
}

pub fn unread(unread: &Unread) -> String {
    match unread {
        Unread::Refused(refused) => view::design::sentence(refused),
        Unread::NoProgram => say!(no_program_runs_under_name).to_owned(),
        Unread::NoCode => say!(ops_programs_code_is_not).to_owned(),
        Unread::NoSchema | Unread::BadSchema => say!(ops_program_does_not_say).to_owned(),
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
            tally(&[
                (15, say!(approved_in_text)),
                (0, say!(declined_in_text)),
                (1, say!(refused_in_text)),
            ]),
            "15 approved, 1 refused"
        );
        assert_eq!(landed(Verb::Approve, 15), "Approved · 15");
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
