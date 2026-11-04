//! Key delivery: a request names a one-time key and is answered once in its thread, a requester
//! withdraws an open one, and a key is given unasked. Who reads a direct room's keys is readers.rs'.
use super::*;

const DM: &str = "dm-1-10";
const AGENT_SIGNS: Principal = Principal::Account(AGENT);

fn agent_dm() -> Chat {
    let mut chat = Chat::default();
    let open = Op::CreateDmChannel {
        counterpart: AGENT,
        name: "ada and her agent".into(),
    };
    chat.ok(&ADA, open);
    chat
}

fn request(id: &str, label: &str) -> Op {
    Op::RequestKey {
        channel_id: DM.into(),
        message_id: id.into(),
        label: label.into(),
        recipient: [7; 32],
    }
}

fn answer(request: u64, id: &str, sealed: &[u8]) -> Op {
    Op::AnswerKey {
        channel_id: DM.into(),
        request,
        message_id: id.into(),
        sealed: sealed.to_vec(),
    }
}

fn withdraw(request: u64, id: &str) -> Op {
    Op::WithdrawKeyRequest {
        channel_id: DM.into(),
        request,
        message_id: id.into(),
    }
}

fn keys(chat: &Chat, channel_id: &str, seqs: &[u64]) -> Vec<(u64, KeyRow)> {
    let asked = Query::Keys {
        channel_id: channel_id.into(),
        seqs: seqs.to_vec(),
    };
    match chat.ask(asked) {
        Reply::Keys(rows) => rows,
        other => panic!("{other:?}"),
    }
}

fn notice_of(chat: &Chat, channel_id: &str, seq: u64) -> crate::Notice {
    let row = crate::state::message(&chat.reads(), channel_id, seq).unwrap();
    row.notice().cloned().expect("a key op posts a notice")
}

fn requested(chat: &mut Chat) -> u64 {
    chat.ok(&AGENT_SIGNS, request("key-1", "OPENAI_API_KEY"));
    let row = crate::state::MESSAGE_IDS.get(&chat.reads(), &"key-1".to_owned());
    row.unwrap().unwrap().1
}

#[test]
fn a_request_is_answered_once_in_its_thread_and_reads_back_sealed() {
    let mut chat = agent_dm();
    let at = requested(&mut chat);
    let asked = notice_of(&chat, DM, at);
    assert_eq!(
        (asked.kind.as_str(), asked.subject.as_str()),
        ("key-request", "OPENAI_API_KEY")
    );
    assert_eq!(asked.status, Status::Running);
    let open = KeyRow::Request {
        requester: AGENT,
        label: "OPENAI_API_KEY".into(),
        recipient: [7; 32],
        state: KeyRequestState::Open,
    };
    assert_eq!(keys(&chat, DM, &[at]), [(at, open)]);

    chat.ok(&ADA, answer(at, "key-1-answer", b"sealed"));
    let answered_at = at + 1;
    let reply = crate::state::message(&chat.reads(), DM, answered_at).unwrap();
    assert_eq!(reply.thread, Some(at));
    let answered = notice_of(&chat, DM, answered_at);
    assert_eq!(
        (answered.kind.as_str(), answered.group),
        ("key-answer", asked.group)
    );
    assert_eq!(answered.status, Status::Passed);
    let closed = KeyRow::Request {
        requester: AGENT,
        label: "OPENAI_API_KEY".into(),
        recipient: [7; 32],
        state: KeyRequestState::Answered {
            seq: answered_at,
            by: 1,
            sealed: b"sealed".to_vec(),
        },
    };
    let answer_row = KeyRow::Answer { request: at };
    assert_eq!(
        keys(&chat, DM, &[at, answered_at, 99]),
        [(at, closed), (answered_at, answer_row)]
    );

    let again = chat.refused(&ADA, answer(at, "key-1-again", b"other"));
    assert_eq!(again, code::WRONG_STATE);
    let late = chat.refused(&AGENT_SIGNS, withdraw(at, "key-1-late"));
    assert_eq!(late, code::WRONG_STATE);
}

#[test]
fn only_whoever_may_post_answers_and_only_a_request_takes_an_answer() {
    let mut chat = agent_dm();
    let at = requested(&mut chat);
    let stranger = chat.refused(&CY, answer(at, "cy-answer", b"sealed"));
    assert_eq!(stranger, code::UNAUTHORIZED);
    let nothing_there = chat.refused(&ADA, answer(at + 5, "ada-answer", b"sealed"));
    assert_eq!(nothing_there, code::NOT_FOUND);
    let empty = chat.refused(&ADA, answer(at, "ada-empty", b""));
    assert_eq!(empty, code::INVALID_INPUT);
    let blank = chat.refused(&AGENT_SIGNS, request("key-2", "  "));
    assert_eq!(blank, code::INVALID_INPUT);
}

#[test]
fn a_withdrawn_request_takes_no_answer() {
    let mut chat = agent_dm();
    let at = requested(&mut chat);
    chat.ok(&AGENT_SIGNS, withdraw(at, "key-1-withdrawn"));
    let withdrawn = notice_of(&chat, DM, at + 1);
    assert_eq!(withdrawn.status, Status::Failed);
    let rows = keys(&chat, DM, &[at]);
    let Some((_, KeyRow::Request { state, .. })) = rows.first() else {
        panic!("the request reads back");
    };
    assert_eq!(*state, KeyRequestState::Withdrawn);
    let late = chat.refused(&ADA, answer(at, "key-1-answer", b"sealed"));
    assert_eq!(late, code::WRONG_STATE);
}
