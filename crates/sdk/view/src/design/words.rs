//! The words every view says of a host's answer: a refusal, and a write
//! that did not land. One table, so no view words them its own way (the
//! Expo app's `src/write/words.ts:72-85`).

use ::program::{Ending, OF_NO_ACCOUNT, Unsigned};

use crate::Words;
use crate::bulk;
use crate::host::{Ended, Error, may_have_left};
use crate::methods::{Submitted, refusal};
use crate::nobody::Nobody;
use crate::schema::Unread;

pub fn heard(lines: impl IntoIterator<Item = String>) -> String {
    let said = lines.into_iter().map(|line| {
        let line = line.trim().trim_matches('·').trim();
        line.trim_end_matches('.').replace(" · ", ", ")
    });
    let said: Vec<String> = said.filter(|line| !line.is_empty()).collect();
    said.join(". ")
}

pub fn listed(names: &[String]) -> String {
    const NAMED_WHOLE: usize = 4;
    const NAMED_BEFORE_OTHERS: usize = 2;
    match names {
        [] => String::new(),
        [name] => name.clone(),
        [names @ .., last] if names.len() < NAMED_WHOLE => {
            let names = names.join(", ");
            say!(names_and_last, names, last)
        }
        names => {
            let (named, others) = names.split_at(NAMED_BEFORE_OTHERS);
            let (named, others) = (named.join(", "), others.len());
            say!(named_and_others_others, named, others)
        }
    }
}

/// An amount of storage or traffic, by the unit that keeps it short.
pub fn bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return say!(bytes_b, bytes);
    }
    let mut value = bytes as f64 / 1024.;
    let mut unit = 0;
    while (value >= 1024.) & (unit + 1 < UNITS.len()) {
        value /= 1024.;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// The words with their first letter raised, as a badge or a line that opens says them. A first
/// word that brings a capital of its own, as iPhone does, stays as written.
pub fn capital(words: &str) -> String {
    let first_word = words.split_whitespace().next().unwrap_or_default();
    if first_word.chars().skip(1).any(char::is_uppercase) {
        return String::from(words);
    }
    let mut letters = words.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

pub fn program_called(id: &str) -> String {
    capital(super::program_name(id))
}

/// Whether a part of a link's path is only an id something made up, a long number or a run of hex
/// after a word or none: `call-9b77…`, a page's number. It tells a person nothing.
pub fn is_made_up(part: &str) -> bool {
    let mut pieces: Vec<&str> = part.split('-').collect();
    let leads_with_a_word = pieces[0].bytes().all(|byte| byte.is_ascii_lowercase());
    if leads_with_a_word {
        pieces.remove(0);
    }
    let is_code = |piece: &&str| {
        let is_number = piece.bytes().all(|byte| byte.is_ascii_digit());
        let is_hex = piece.bytes().all(|byte| byte.is_ascii_hexdigit());
        let (many, long) = (piece.len() >= MADE_UP_DIGITS, piece.len() >= MADE_UP_HEX);
        (is_number & many) | (is_hex & long)
    };
    !pieces.is_empty() & pieces.iter().all(is_code)
}

const MADE_UP_DIGITS: usize = 9;
const MADE_UP_HEX: usize = 16;

/// A refusal as a person reads it: the program's or the node's own
/// sentence, but a program off the roster comes back as its bare id, so it
/// is said in full (`crates/mobile-core/src/lib.rs:104-118`): "This workspace
/// runs no program called activity." One on the roster that does not run
/// comes back under the same code as the node's own sentence.
pub fn sentence(error: &Error) -> String {
    match error.code.as_str() {
        ::error::code::UNKNOWN_PROGRAM if program::is_id(&error.message) => {
            no_program_called(&error.message)
        }
        _ if bulk::is_not_run_here(error) => {
            let began = bulk::BEGAN_AT_PROTOCOL;
            say!(this_network_cant_take_these, began)
        }
        refusal::STALE_CONNECTION => say!(app_had_just_reconnected_try).to_owned(),
        _ if error.message == OF_NO_ACCOUNT => Nobody::NoAccount.before(say!(do_this)),
        _ => for_a_person(&error.message),
    }
}

const NEEDS_A_VOTE: Words = crate::sentences::this_needs_vote_of_networks;
const ACCOUNT: Words = Words::as_is("account");

fn for_a_person(refusal: &str) -> String {
    let Some(ending) = Ending::of(refusal) else {
        return refusal.to_owned();
    };
    let named = match ending.signers().as_slice() {
        [account] => ending
            .signer
            .strip_suffix(&format!(" ({ACCOUNT} {account})")),
        _ => None,
    };
    match (&ending.what, named) {
        (Unsigned::AsVoteOf(_) | Unsigned::ByTheScheduler | Unsigned::VoteInstead { .. }, _) => {
            NEEDS_A_VOTE.to_owned()
        }
        (Unsigned::Itself | Unsigned::Instead { .. }, Some(name)) => {
            say!(this_needs_name_s_approval, name)
        }
        (Unsigned::Itself | Unsigned::Instead { .. }, None) => match without_asks(ending.said) {
            "" => refusal.to_owned(),
            said => format!("{said}."),
        },
    }
}

fn without_asks(said: &str) -> &str {
    let said = clause(said.trim_end());
    match Ending::of(said) {
        Some(ending) => without_asks(ending.said),
        None => said,
    }
}

/// What a program, the node or the host said, to go on with in a sentence that ends in its own stop.
pub fn clause(said: &str) -> &str {
    said.trim_end_matches('.')
}

fn no_program_called(id: &str) -> String {
    say!(this_network_runs_no_program, id)
}

/// Why the interface of `program` did not read.
pub fn unread(program: &str, unread: &Unread) -> String {
    match unread {
        Unread::Refused(refusal) => {
            let why = sentence(refusal);
            say!(reading_program_s_code_why, program, why)
        }
        Unread::NoProgram => no_program_called(program),
        Unread::NoCode => say!(this_node_doesnt_hold_program, program),
        Unread::NoSchema => say!(program_s_code_carries_no, program),
        Unread::BadSchema => say!(program_s_schema_doesnt_read, program),
    }
}

/// What a write that did not land says, or `None` when it landed
/// (`src/write/words.ts:77-85`): refused, in the program's or the node's
/// words; not approved by the person (a cancelled confirm, `consent_refused`),
/// which is no failure ([`Ended::is_declined`]); never put to them (`not_asked`),
/// which is one; in doubt, since it may have
/// landed; not sent, because no node was reached, no node is connected, or
/// the host refused it before the send.
/// A view shows it where the write was asked for.
///
/// It says how things stand as the host answers. [`Host::ended`](crate::Host::ended) waits a write
/// in doubt out, and [`ended`] says how it ended.
pub fn failure(answer: &Result<Submitted, Error>) -> Option<String> {
    failure_as(answer, did_not_go_through)
}

/// [`failure`], for a view that names what did not happen itself: `refused` makes its sentence of why
/// ("Couldn't delete github: .."), in place of the one that begins with "That didn’t go through". How a
/// write ended otherwise is a whole sentence already, and is said as it is.
pub fn failure_as(
    answer: &Result<Submitted, Error>,
    refused: impl FnOnce(&str) -> String,
) -> Option<String> {
    match answer {
        Ok(Submitted::Applied { .. }) => None,
        Ok(Submitted::Refused { refusal, .. }) => Some(refused(&sentence(refusal))),
        Ok(Submitted::InDoubt { .. }) => Some(IN_DOUBT.to_owned()),
        Err(error) => Some(unsent(error).unwrap_or_else(|| refused(&sentence(error)))),
    }
}

/// Why a write that ended was refused, for whoever hands its ending on to a page that names what did
/// not happen itself. None where it landed, and where [`ended`] is the whole of what there is to say:
/// nobody can tell, no block took it, the person declined it, or it was not sent.
pub fn why_refused(ended: &Ended) -> Option<&Error> {
    match ended {
        Ended::Refused(refusal) => Some(refusal),
        Ended::Unsent(error) => unsent(error).is_none().then_some(error),
        Ended::Applied(_) | Ended::Lost | Ended::Unknown => None,
    }
}

/// What a write that ended without landing says, or `None` when it landed: the words of [`failure`],
/// and of one no block took.
pub fn ended(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Applied(_) => None,
        Ended::Refused(refusal) => Some(did_not_go_through(&sentence(refusal))),
        Ended::Unsent(error) => {
            Some(unsent(error).unwrap_or_else(|| did_not_go_through(&sentence(error))))
        }
        Ended::Lost => Some(NO_BLOCK.to_owned()),
        Ended::Unknown => Some(IN_DOUBT.to_owned()),
    }
}

/// The network of `chain` as a person calls it, without the salt that tells it from another of its name.
pub fn network_called(chain: &str) -> &str {
    chain.split('#').next().unwrap_or(chain)
}

/// Why a page has nothing to show while the network of `chain` is away
/// ([`host::unreached`](crate::host::unreached)), then what comes next, where the app has said nothing nearer
/// ([`HostNetworkAway`](crate::methods::HostNetworkAway)).
pub fn away(chain: &str) -> (String, Words) {
    let network = network_called(chain);
    (
        say!(cant_connect_to_network_right_now, network),
        crate::sentences::it_opens_by_itself_once_it,
    )
}

const IN_DOUBT: Words = crate::sentences::this_may_have_gone_through;

const NO_BLOCK: Words = crate::sentences::that_didnt_go_through_network;

const NOT_APPROVED: Words = crate::sentences::nothing_was_done_it_wasnt;

const NOT_ASKED: Words = crate::sentences::nothing_was_done_app_couldnt;

fn did_not_go_through(why: &str) -> String {
    say!(that_didnt_go_through_why, why)
}

/// What is said of a write the app itself did not send; none where it was refused.
fn unsent(error: &Error) -> Option<String> {
    Some(match error.code.as_str() {
        refusal::CONSENT_REFUSED => NOT_APPROVED.to_owned(),
        refusal::NOT_ASKED => NOT_ASKED.to_owned(),
        refusal::NEEDS_GESTURE => say!(not_sent_that_press_is_spent).to_owned(),
        refusal::RPC_CLIENT => say!(not_sent_node_cant_be).to_owned(),
        refusal::NOT_CONNECTED => say!(not_sent_not_connected_to).to_owned(),
        refusal::ASKED_ELSEWHERE => error.message.clone(),
        _ if may_have_left(error) => IN_DOUBT.to_owned(),
        code if refusal::ALL.contains(&code) => {
            let why = sentence(error);
            say!(not_sent_why, why)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(code: &str, message: &str) -> Error {
        Error::new(code, message)
    }

    #[test]
    fn a_refusal_says_its_own_sentence_but_a_missing_program_in_full() {
        assert_eq!(
            sentence(&error("not_found", "No such room.")),
            "No such room."
        );
        assert_eq!(
            sentence(&error("unknown_program", "activity")),
            "This workspace runs no program called activity."
        );
        assert_eq!(
            sentence(&error("unknown_program", "$bulk")),
            "This workspace can’t take these changes as one yet. It can from protocol 3, once that is approved here."
        );
        assert_eq!(
            sentence(&error("unauthorized", OF_NO_ACCOUNT)),
            "Create an account to do this"
        );
        let stopped = "activity is on the roster at code 0a but does not run: trap: no fuel";
        assert_eq!(sentence(&error("unknown_program", stopped)), stopped);
    }

    const KEPT_FROM: &str = "account 2 may not write design, a room of ducktape-industries/chat: it is Ada (account 7)'s, and its policy Only me (#7) lets its owner alone write it. The item's key is {\"utf8\":\"channel/design\"}. An AmendItem with add account 2, which its owner sends, lets it write this item from then on.";

    fn read(refusal: &str) -> String {
        sentence(&error("unauthorized", refusal))
    }

    #[test]
    fn a_person_reads_whose_approval_it_needs_where_a_refusal_sends_an_agent_to_them() {
        let owner = "Ada (account 7)";
        for asks in [
            format!("Ask {owner} through o/approvals to sign this op"),
            format!("Ask {owner} to send this op"),
        ] {
            assert_eq!(
                read(&format!("{KEPT_FROM} {asks}")),
                "This needs Ada’s approval."
            );
        }
        let voters =
            "the person who manages each validator's computer, never the computer's own account,";
        let vote =
            format!("Ask {voters} through o/approvals to sign this op as a vote of the role halo");
        let placed = format!("halo places it by the vote. {vote}");
        assert_eq!(read(&placed), NEEDS_A_VOTE.said());
        assert_eq!(read(&vote), NEEDS_A_VOTE.said());
    }

    #[test]
    fn a_refusal_that_names_nobody_loses_the_ask_and_keeps_what_it_says() {
        let owners = "only the network's owners, accounts 7 and 8, set it.";
        let ask = "Ask one of them through o/approvals to sign this op";
        assert_eq!(read(&format!("{owners} {ask}")), owners);
        let by_number = "Ask account 7 through o/approvals to sign this op";
        assert_eq!(read(&format!("{owners} {by_number}. {ask}")), owners);
        assert_eq!(read(ask), ask, "it says nothing else");
        let commit = format!("{owners} Ask account 7 through o/approvals to sign this commit");
        assert_eq!(read(&commit), commit, "not the refused op");
    }

    #[test]
    fn a_row_is_heard_as_the_lines_it_draws_and_the_empty_ones_say_nothing() {
        let lines = [
            "T-12 · Paint the hull",
            "Active · ",
            "",
            "Two coats are on.",
        ];
        assert_eq!(
            heard(lines.map(String::from)),
            "T-12, Paint the hull. Active. Two coats are on"
        );
    }

    #[test]
    fn a_network_that_is_away_is_named_without_its_salt() {
        let (title, note) = away("testpond#0a1b2c3d");
        assert_eq!(title, "Can't connect to testpond right now");
        assert_eq!(note, crate::sentences::it_opens_by_itself_once_it);
    }

    #[test]
    fn a_view_that_names_what_did_not_happen_is_given_why_alone() {
        let frame = [0; 32];
        let said = |answer| failure_as(&answer, |why| format!("Couldn't delete github: {why}"));
        let refused = Submitted::Refused {
            frame,
            until: 9,
            refusal: error("wrong_state", "It is in use."),
        };
        let why = said(Ok(refused));
        assert_eq!(
            why.as_deref(),
            Some("Couldn't delete github: It is in use.")
        );
        let why = said(Err(error("unavailable", "no answer")));
        assert_eq!(why.as_deref(), Some("Couldn't delete github: no answer"));
        let in_doubt = said(Ok(Submitted::InDoubt { frame, until: 9 }));
        assert_eq!(in_doubt.as_deref(), Some(IN_DOUBT.said()));
        let not_asked = said(Err(error(refusal::NOT_ASKED, "another one waits")));
        assert_eq!(not_asked.as_deref(), Some(NOT_ASKED.said()));
    }

    #[test]
    fn whoever_hands_an_ending_on_tells_a_refusal_from_what_is_said_whole() {
        let refused = error("wrong_state", "It is in use.");
        for ended in [
            Ended::Refused(refused.clone()),
            Ended::Unsent(refused.clone()),
        ] {
            assert_eq!(why_refused(&ended), Some(&refused));
        }
        let declined = error(refusal::CONSENT_REFUSED, "the person did not confirm");
        let whole = [Ended::Unsent(declined), Ended::Lost, Ended::Unknown];
        for ended in whole {
            assert_eq!(why_refused(&ended), None, "{ended:?}");
        }
    }

    #[test]
    fn a_write_that_did_not_land_says_why_by_what_is_known_of_it() {
        let frame = [0; 32];
        assert_eq!(
            failure(&Ok(Submitted::Applied {
                frame,
                until: 9,
                output: Vec::new(),
            })),
            None
        );
        let said = |answer| failure(&answer).unwrap();
        assert_eq!(
            said(Ok(Submitted::Refused {
                frame,
                until: 9,
                refusal: error("wrong_state", "The room is closed."),
            })),
            "That didn’t go through: The room is closed."
        );
        assert_eq!(
            said(Ok(Submitted::InDoubt { frame, until: 9 })),
            "This may have gone through: no answer came back. What you see is read again from the computer."
        );
        assert_eq!(
            said(Err(error(refusal::RPC_CLIENT, "connection refused"))),
            "Not sent: the computer can’t be reached. Check the connection, then try again."
        );
        assert_eq!(
            said(Err(error(refusal::NOT_CONNECTED, "no node"))),
            "Not sent: not connected to a computer."
        );
        assert_eq!(
            said(Err(error(refusal::NEEDS_GESTURE, "needs a press or key"))),
            "Not sent: it took too long to get ready. Press once more."
        );
        assert_eq!(
            said(Err(error(refusal::SESSION_LOCKED, "Unlock a key first."))),
            "Not sent: Unlock a key first."
        );
        let gave_way = "view belongs to a previous network connection";
        let gave_way = error(refusal::STALE_CONNECTION, gave_way);
        assert_eq!(
            sentence(&gave_way),
            "The app had just reconnected. Try again."
        );
        assert_eq!(
            said(Err(gave_way)),
            "Not sent: The app had just reconnected. Try again."
        );
        assert_eq!(
            said(Err(error(
                refusal::CONSENT_REFUSED,
                "the person did not confirm"
            ))),
            "Nothing was done: it wasn’t approved."
        );
        assert_eq!(
            said(Err(error(refusal::NOT_ASKED, "another one waits"))),
            NOT_ASKED.said()
        );
        let waits = "It waits for you in Approvals on your other device.";
        assert_eq!(said(Err(error(refusal::ASKED_ELSEWHERE, waits))), waits);
        assert_eq!(
            said(Err(error(refusal::REQUEST_CLOSED, "closed"))),
            "This may have gone through: no answer came back. What you see is read again from the computer."
        );
        assert_eq!(
            said(Err(error("unknown_program", "activity"))),
            "That didn’t go through: This workspace runs no program called activity."
        );
    }

    #[test]
    fn a_first_word_with_a_capital_of_its_own_stays_as_written() {
        assert_eq!(super::capital("in this task"), "In this task");
        assert_eq!(super::capital("iPhone build"), "iPhone build");
        assert_eq!(
            super::capital("macOS signing · in #infra"),
            "macOS signing · in #infra"
        );
        assert_eq!(super::capital("pay the Printer"), "Pay the Printer");
    }
}
