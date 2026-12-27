//! The words every view says of a host's answer: a refusal, and a write
//! that did not land. One table, so no view words them its own way (the
//! Expo app's `src/write/words.ts:72-85`).

use ::program::{Ending, Unsigned};

use crate::bulk;
use crate::host::{Ended, Error, may_have_left};
use crate::methods::{Submitted, refusal};
use crate::schema::Unread;
use crate::{Tongue, Words, says};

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
            says!(format!("{names} and {last}"), format!("{names}, {last}"))
        }
        names => {
            let (named, others) = names.split_at(NAMED_BEFORE_OTHERS);
            let (named, others) = (named.join(", "), others.len());
            says!(
                format!("{named} and {others} others"),
                format!("{named} 외 {others}")
            )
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
            no_program_called(&error.message)
        }
        _ if bulk::is_not_run_here(error) => {
            let began = bulk::BEGAN_AT_PROTOCOL;
            says!(
                format!(
                    "This network can’t take these changes as one yet. It can from protocol {began}, once its validators vote it in."
                ),
                format!(
                    "이 네트워크는 아직 변경 사항을 한 번에 처리할 수 없습니다. 검증인들이 투표로 프로토콜 버전 {began} 이상을 채택하면 가능합니다."
                )
            )
        }
        _ => for_a_person(&error.message),
    }
}

const NEEDS_A_VOTE: Words = Words::new(
    "This needs a vote of the network’s validators.",
    "네트워크 검증인 투표가 필요합니다.",
);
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
            says!(
                format!("This needs {name}’s approval."),
                format!("{name}의 승인이 필요합니다.")
            )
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
    says!(
        format!("This network runs no program called {id}."),
        format!("이 네트워크에는 {id} 프로그램이 없습니다.")
    )
}

/// Why the interface of `program` did not read.
pub fn unread(program: &str, unread: &Unread) -> String {
    match unread {
        Unread::Refused(refusal) => {
            let why = sentence(refusal);
            says!(
                format!("Reading {program}’s code: {why}"),
                format!("{program} 코드를 읽지 못했습니다: {why}")
            )
        }
        Unread::NoProgram => no_program_called(program),
        Unread::NoCode => says!(
            format!("This node doesn’t hold {program}’s code."),
            format!("이 노드에는 {program} 코드가 없습니다.")
        ),
        Unread::NoSchema => says!(
            format!(
                "{program}’s code carries no schema, so nothing can ask or write to it by name: rebuild the program with its schema."
            ),
            format!(
                "{program} 코드에 스키마가 없어 이름으로 조회하거나 쓸 수 없습니다. 스키마를 포함해 프로그램을 다시 빌드하세요."
            )
        ),
        Unread::BadSchema => says!(
            format!("{program}’s schema doesn’t read."),
            format!("{program} 스키마를 읽지 못했습니다.")
        ),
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
    match answer {
        Ok(Submitted::Applied { .. }) => None,
        Ok(Submitted::Refused { refusal, .. }) => Some(did_not_go_through(refusal)),
        Ok(Submitted::InDoubt { .. }) => Some(IN_DOUBT.to_owned()),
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
        Ended::Lost => Some(NO_BLOCK.to_owned()),
        Ended::Unknown => Some(IN_DOUBT.to_owned()),
    }
}

/// Why a page has nothing to show while the network of `chain` is away
/// ([`host::unreached`](crate::host::unreached)), then what comes next, in the words the app's own shell
/// says it in where it has no programs to list.
pub fn away(chain: &str, tongue: Tongue) -> (String, &'static str) {
    let network = chain.split('#').next().unwrap_or(chain);
    says!(
        tongue;
        (
            format!("Can't connect to {network} right now"),
            "It opens by itself once it connects.",
        ),
        (
            format!("지금 {network}에 연결할 수 없습니다"),
            "연결되면 자동으로 열립니다.",
        )
    )
}

const IN_DOUBT: Words = Words::new(
    "This may have gone through: no answer came back. What you see is read again from the node.",
    "응답이 없어 반영됐는지 알 수 없습니다. 화면 내용은 노드에서 다시 불러왔습니다.",
);

const NO_BLOCK: Words = Words::new(
    "That didn’t go through: the network didn’t take it in time. Try again.",
    "반영되지 않았습니다. 네트워크가 제때 받지 못했습니다. 다시 시도하세요.",
);

const NOT_APPROVED: Words = Words::new(
    "Nothing was done: it wasn’t approved.",
    "승인하지 않아 아무것도 바뀌지 않았습니다.",
);

const NOT_ASKED: Words = Words::new(
    "Nothing was done: the app couldn’t ask you to approve it. Answer what it asks first, then try again.",
    "승인을 요청하지 못해 아무것도 바뀌지 않았습니다. 앱이 먼저 묻는 것에 답한 뒤 다시 시도하세요.",
);

fn did_not_go_through(error: &Error) -> String {
    let why = sentence(error);
    says!(
        format!("That didn’t go through: {why}"),
        format!("반영되지 않았습니다: {why}")
    )
}

fn unsent(error: &Error) -> String {
    match error.code.as_str() {
        refusal::CONSENT_REFUSED => NOT_APPROVED.to_owned(),
        refusal::NOT_ASKED => NOT_ASKED.to_owned(),
        refusal::RPC_CLIENT => says!(
            "Not sent: the node can’t be reached. Check the connection, then try again.",
            "보내지 못했습니다. 노드에 연결할 수 없습니다. 연결을 확인한 뒤 다시 시도하세요."
        )
        .to_owned(),
        refusal::NOT_CONNECTED => says!(
            "Not sent: not connected to a node.",
            "보내지 못했습니다. 노드에 연결되어 있지 않습니다."
        )
        .to_owned(),
        _ if may_have_left(error) => IN_DOUBT.to_owned(),
        code if refusal::ALL.contains(&code) => {
            let why = sentence(error);
            says!(
                format!("Not sent: {why}"),
                format!("보내지 못했습니다: {why}")
            )
        }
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
        assert_eq!(
            away("testpond#0a1b2c3d", Tongue::English),
            (
                "Can't connect to testpond right now".to_owned(),
                "It opens by itself once it connects."
            )
        );
        assert_eq!(
            away("testpond#0a1b2c3d", Tongue::Korean).0,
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
            "Nothing was done: it wasn’t approved."
        );
        assert_eq!(
            said(Err(error(refusal::NOT_ASKED, "another one waits"))),
            NOT_ASKED.said()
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
