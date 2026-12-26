//! The words every view says of a host's answer: a refusal, and a write
//! that did not land. One table, so no view words them its own way (the
//! Expo app's `src/write/words.ts:72-85`).

use crate::bulk;
use crate::host::{Ended, Error, may_have_left};
use crate::methods::{Submitted, refusal};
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
            format!("{} and {last}", names.join(", "))
        }
        names => {
            let (named, others) = names.split_at(NAMED_BEFORE_OTHERS);
            format!("{} and {} others", named.join(", "), others.len())
        }
    }
}

/// The words with their first letter raised, as a badge or a line that opens says them.
pub fn capital(words: &str) -> String {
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
/// is said in full (`crates/mobile-core/src/lib.rs:104-118`): "This network
/// runs no program called activity." One on the roster that does not run
/// comes back under the same code as the node's own sentence.
pub fn sentence(error: &Error) -> String {
    match error.code.as_str() {
        ::error::code::UNKNOWN_PROGRAM if program::is_id(&error.message) => {
            format!("This network runs no program called {}.", error.message)
        }
        _ if bulk::is_not_run_here(error) => format!(
            "This network can’t take these changes as one yet. It can from protocol {}, once its validators vote it in.",
            bulk::BEGAN_AT_PROTOCOL
        ),
        _ => error.message.clone(),
    }
}

/// What a program, the node or the host said, to go on with in a sentence that ends in its own stop.
pub fn clause(said: &str) -> &str {
    said.trim_end_matches('.')
}

/// Why the interface of `program` did not read.
pub fn unread(program: &str, unread: &Unread) -> String {
    match unread {
        Unread::Refused(refusal) => format!("Reading {program}’s code: {}", sentence(refusal)),
        Unread::NoProgram => format!("This network runs no program called {program}."),
        Unread::NoCode => format!("This node doesn’t hold {program}’s code."),
        Unread::NoSchema => {
            format!(
                "{program}’s code carries no schema, so nothing can ask or write to it by name: rebuild the program with its schema."
            )
        }
        Unread::BadSchema => format!("{program}’s schema doesn’t read."),
    }
}

/// What a write that did not land says, or `None` when it landed
/// (`src/write/words.ts:77-85`): refused, in the program's or the node's
/// words, or by the person (a cancelled confirm, `consent_refused`); in
/// doubt, since it may have landed; not sent, because no node was
/// reached, no node is connected, or the host refused it before the send.
/// A view shows it where the write was asked for.
///
/// It says how things stand as the host answers. [`Host::ended`](crate::Host::ended) waits a write
/// in doubt out, and [`ended`] says how it ended.
pub fn failure(answer: &Result<Submitted, Error>) -> Option<String> {
    match answer {
        Ok(Submitted::Applied { .. }) => None,
        Ok(Submitted::Refused { refusal, .. }) => Some(did_not_go_through(refusal)),
        Ok(Submitted::InDoubt { .. }) => Some(IN_DOUBT.into()),
        Err(error) => Some(unsent(error)),
    }
}

/// What a write that ended without landing says, or `None` when it landed: the words of [`failure`],
/// and of one no block took.
pub fn ended(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Applied(_) => None,
        Ended::Refused(refusal) => Some(did_not_go_through(refusal)),
        Ended::Unsent(error) => Some(unsent(error)),
        Ended::Lost => Some(NO_BLOCK.into()),
        Ended::Unknown => Some(IN_DOUBT.into()),
    }
}

/// Why a page has nothing to show while the network of `chain` is away
/// ([`host::unreached`](crate::host::unreached)), then what comes next, in the words the app's own shell
/// says it in where it has no programs to list.
pub fn away(chain: &str, korean: bool) -> (String, &'static str) {
    let network = chain.split('#').next().unwrap_or(chain);
    match korean {
        true => (
            format!("지금 {network}에 연결할 수 없습니다"),
            "연결되면 저절로 열립니다.",
        ),
        false => (
            format!("Can't connect to {network} right now"),
            "It opens by itself once it connects.",
        ),
    }
}

const IN_DOUBT: &str =
    "This may have gone through: no answer came back. What you see is read again from the node.";

const NO_BLOCK: &str = "That didn’t go through: the network didn’t take it in time. Try again.";

fn did_not_go_through(error: &Error) -> String {
    format!("That didn’t go through: {}", sentence(error))
}

fn unsent(error: &Error) -> String {
    match error.code.as_str() {
        refusal::CONSENT_REFUSED => did_not_go_through(error),
        refusal::RPC_CLIENT => {
            "Not sent: the node can’t be reached. Check the connection, then try again.".into()
        }
        refusal::NOT_CONNECTED => "Not sent: not connected to a node.".into(),
        _ if may_have_left(error) => IN_DOUBT.into(),
        code if refusal::ALL.contains(&code) => format!("Not sent: {}", sentence(error)),
        _ => did_not_go_through(error),
    }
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
            "This network runs no program called activity."
        );
        assert_eq!(
            sentence(&error("unknown_program", "$bulk")),
            "This network can’t take these changes as one yet. It can from protocol 3, once its validators vote it in."
        );
        let stopped = "activity is on the roster at code 0a but does not run: trap: no fuel";
        assert_eq!(sentence(&error("unknown_program", stopped)), stopped);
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
        assert_eq!(
            away("testpond#0a1b2c3d", false),
            (
                "Can't connect to testpond right now".to_owned(),
                "It opens by itself once it connects."
            )
        );
        assert_eq!(
            away("testpond#0a1b2c3d", true).0,
            "지금 testpond에 연결할 수 없습니다"
        );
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
            "This may have gone through: no answer came back. What you see is read again from the node."
        );
        assert_eq!(
            said(Err(error(refusal::RPC_CLIENT, "connection refused"))),
            "Not sent: the node can’t be reached. Check the connection, then try again."
        );
        assert_eq!(
            said(Err(error(refusal::NOT_CONNECTED, "no node"))),
            "Not sent: not connected to a node."
        );
        assert_eq!(
            said(Err(error(refusal::SESSION_LOCKED, "Unlock a key first."))),
            "Not sent: Unlock a key first."
        );
        assert_eq!(
            said(Err(error(
                refusal::CONSENT_REFUSED,
                "the person did not confirm"
            ))),
            "That didn’t go through: the person did not confirm"
        );
        assert_eq!(
            said(Err(error(refusal::REQUEST_CLOSED, "closed"))),
            "This may have gone through: no answer came back. What you see is read again from the node."
        );
        assert_eq!(
            said(Err(error("unknown_program", "activity"))),
            "That didn’t go through: This network runs no program called activity."
        );
    }
}
