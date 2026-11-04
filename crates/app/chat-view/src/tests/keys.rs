//! A secret asked for in a room (J-840): the composer's lock asks with a one-time key kept on
//! this device, another member's card takes the secret in a secure field and sends it sealed to
//! that key, and the asker's card opens it with the key kept here, which goes once it has.
use super::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use chat::{KeyRequestState, KeyRow};
use view::methods::{ClipboardWrite, StoreSecretGet, StoreSecretSet};

const ASKER: [u8; 32] = [3; 32];
const LABEL: &str = "OPENAI_API_KEY";
const VALUE: &str = "sk-live-123";

type Kept = Rc<RefCell<BTreeMap<String, Vec<u8>>>>;

fn request_row(author: u64) -> MsgRow {
    let notice = chat::Notice {
        kind: "key-request".into(),
        group: "key/m3".into(),
        subject: LABEL.into(),
        link: None,
        status: chat::message::Status::Running,
        detail: "asks for this key".into(),
        concerns: Vec::new(),
    };
    MsgRow {
        blocks: vec![chat::Block::Notice(notice)],
        ..row(3, author, "")
    }
}

fn request(requester: u64, state: KeyRequestState) -> KeyRow {
    KeyRow::Request {
        requester,
        label: LABEL.into(),
        recipient: delivery::public(&ASKER),
        state,
    }
}

fn served(author: u64, key: KeyRow, touch: bool) -> (TestAppContext, Kept) {
    let (mut cx, _view) = opened();
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let kept: Kept = Rc::default();
    let (get, set) = (kept.clone(), kept.clone());
    cx.host()
        .handle::<StoreSecretGet>(move |name| Ok(get.borrow().get(&name).cloned()));
    cx.host().handle::<StoreSecretSet>(move |(name, value)| {
        match value {
            Some(value) => set.borrow_mut().insert(name, value),
            None => set.borrow_mut().remove(&name),
        };
        Ok(())
    });
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    cx.host()
        .handle::<Ask<::chat::Chat>>(rooms_alone(move |query| {
            Ok(match query {
                Query::Roots { .. } => {
                    Reply::Roots(page(vec![row(1, 7, "hello"), request_row(author)]))
                }
                Query::Keys { seqs, .. } => Reply::Keys(
                    seqs.into_iter()
                        .filter(|seq| *seq == 3)
                        .map(|seq| (seq, key.clone()))
                        .collect(),
                ),
                query => chat_reply(query),
            })
        }));
    cx.host()
        .stream::<Changes<::chat::Chat>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
    (cx, kept)
}

fn submitted(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<::chat::Chat>>()
}

#[test]
fn another_members_card_seals_what_is_pasted_to_the_askers_one_time_key() {
    for touch in [false, true] {
        let (mut cx, _) = served(8, request(8, KeyRequestState::Open), touch);
        assert!(cx.has_text(&words::key_asked(LABEL)), "{:?}", cx.texts());
        cx.simulate_input("chat-message-m3-key-field", VALUE);
        cx.simulate_click("chat-message-m3-key-send");
        cx.run_until_parked();
        let sent = submitted(&cx);
        let Some(Op::AnswerKey {
            channel_id,
            request,
            sealed,
            ..
        }) = sent.last()
        else {
            panic!("no answer went: {sent:?}");
        };
        assert_eq!((channel_id.as_str(), *request), ("general", 3));
        let opened = delivery::Pending::from_seed(ASKER).accept(sealed).unwrap();
        assert_eq!(opened, VALUE.as_bytes());
        let plain = sealed
            .windows(VALUE.len())
            .any(|bytes| bytes == VALUE.as_bytes());
        assert!(!plain, "chat holds only the age file");
    }
}

#[test]
fn the_askers_card_opens_the_answer_with_the_key_this_device_kept_then_drops_it() {
    let seeds = delivery::Seeds {
        ephemeral: [4; 32],
        file_key: [1; 16],
        nonce: [2; 16],
    };
    let file = delivery::seal(delivery::public(&ASKER), &seeds, VALUE.as_bytes()).unwrap();
    let answered = KeyRequestState::Answered {
        seq: 5,
        by: 8,
        sealed: file,
    };
    let (mut cx, kept) = served(7, request(7, answered), false);
    let key = view::methods::encode(&ASKER);
    kept.borrow_mut().insert("keys/m3".into(), key);
    cx.simulate_click("chat-message-m3-key-open");
    cx.run_until_parked();
    assert!(
        kept.borrow().is_empty(),
        "the one-time key goes once it opened the answer"
    );
    let value = format!("{:?}", cx.find("chat-message-m3-key-value"));
    assert!(
        value.contains("secure: true"),
        "the value stays behind a secure field: {value}"
    );
    cx.simulate_click("chat-message-m3-key-copy");
    cx.run_until_parked();
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied.last().map(String::as_str), Some(VALUE));
}

#[test]
fn the_composers_lock_asks_with_a_one_time_key_kept_on_this_device() {
    let (mut cx, kept) = served(8, request(8, KeyRequestState::Withdrawn), false);
    assert!(cx.has_text(words::KEY_WITHDRAWN), "{:?}", cx.texts());
    cx.simulate_click("draft-general/secret");
    cx.run_until_parked();
    assert!(cx.has_text(words::ASK_SECRET), "{:?}", cx.texts());
    cx.simulate_input("chat-key-label", LABEL);
    cx.simulate_click("chat-key-ask");
    cx.run_until_parked();
    let sent = submitted(&cx);
    let Some(Op::RequestKey {
        channel_id,
        message_id,
        label,
        recipient,
    }) = sent.last()
    else {
        panic!("no request went: {sent:?}");
    };
    assert_eq!((channel_id.as_str(), label.as_str()), ("general", LABEL));
    let kept = kept.borrow();
    let secret = &kept[&format!("keys/{message_id}")];
    let secret: [u8; 32] = view::methods::decode(secret).unwrap();
    assert_eq!(delivery::public(&secret), *recipient);
    assert!(
        !cx.has_text(words::KEY_ASK_HOW),
        "the dialog closes once chat took it"
    );
}

#[test]
fn a_keys_read_that_fails_says_so_and_try_again_reads_it_once_more() {
    let (mut cx, _view) = opened();
    let failing = Rc::new(Cell::new(true));
    let fails = failing.clone();
    cx.host()
        .handle::<Ask<::chat::Chat>>(rooms_alone(move |query| match query {
            Query::Roots { .. } => Ok(Reply::Roots(page(vec![row(1, 7, "hello"), request_row(8)]))),
            Query::Keys { .. } if fails.get() => {
                Err(view::host::Error::new("unavailable", "the node is away"))
            }
            Query::Keys { seqs, .. } => Ok(Reply::Keys(
                seqs.into_iter()
                    .filter(|seq| *seq == 3)
                    .map(|seq| (seq, request(8, KeyRequestState::Open)))
                    .collect(),
            )),
            query => Ok(chat_reply(query)),
        }));
    cx.host()
        .stream::<Changes<::chat::Chat>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
    assert!(cx.has_text(words::KEY_UNREAD), "{:?}", cx.texts());
    failing.set(false);
    cx.simulate_click("chat-message-m3-key-retry");
    cx.run_until_parked();
    assert!(!cx.has_text(words::KEY_UNREAD), "{:?}", cx.texts());
    cx.simulate_input("chat-message-m3-key-field", VALUE);
}
