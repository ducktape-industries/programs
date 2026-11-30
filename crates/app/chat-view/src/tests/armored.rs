//! Armored data in a room (J-840): the composer's lock armors what is typed to the picked people's
//! live device keys and this device's, posted as age armor under who it is for, and an armored
//! message opens in place on press only where it was sealed to, its armor copyable by anyone.
use super::*;

use crate::armored;
use mls_view::Agreement;
use view::methods::{ClipboardWrite, StoreSecretGet};

const VALUE: &str = "sk-live-123";

fn mine() -> Agreement {
    Agreement::of([3; 32])
}

fn theirs() -> Agreement {
    Agreement::of([4; 32])
}

fn live(account: u64, device: &Agreement) -> identity::Device {
    identity::Device {
        account,
        key: vec![account as u8; 32],
        kind: identity::DeviceKind::Person,
        entries: vec![identity::DeviceEntry {
            program: chat::PROGRAM.into(),
            agreement_key: device.public,
            mls_signature_key: [0; 32],
            signature: Vec::new(),
            added_at: 0,
        }],
    }
}

fn member(number: u64) -> chat::MemberRow {
    chat::MemberRow {
        principal: Principal::Account(number),
        height: 1,
        time: 1,
    }
}

fn sealed_to(devices: &[Agreement], recipients: &[u64]) -> String {
    let to: Vec<delivery::age::Recipient> = (devices.iter().zip(10u8..))
        .map(|(device, seed)| delivery::age::Recipient {
            key: device.public,
            ephemeral_secret: [seed; 32],
        })
        .collect();
    let file = delivery::age::seal(&to, &[1; 16], &[2; 16], VALUE.as_bytes()).unwrap();
    armored::body(recipients, &delivery::armor::armor(&file))
}

fn served(
    rows: Vec<MsgRow>,
    keys: Vec<identity::Device>,
    touch: bool,
) -> (TestAppContext, Entity<Chat>) {
    let (mut cx, view) = opened_with(|cx| {
        cx.host()
            .handle::<StoreSecretGet>(|_| Ok(Some(view::methods::encode(&[3u8; 32]))));
    });
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    cx.host().handle::<HostId>(|kind| Ok(format!("{kind}-1")));
    let rest = rooms_alone(move |query| {
        Ok(match query {
            Asked::Talk(conversations::Query::Roots { .. }) => {
                Answer::Talk(conversations::Reply::Roots(page(rows.clone())))
            }
            query => chat_reply(query),
        })
    });
    answer_both(&cx.host(), rest);
    cx.host().handle::<Ask<Identity>>(move |query| {
        Ok(match query {
            identity::Query::Devices { account, .. } => identity::Reply::Devices(page(
                (keys.iter())
                    .filter(|device| device.account == account)
                    .cloned()
                    .collect(),
            )),
            identity::Query::Device { .. } => identity::Reply::Device(None),
            query => panic!("unexpected identity query: {query:?}"),
        })
    });
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.room.as_mut().unwrap().members =
            Loadable::Ready(vec![member(7), member(8), member(10)]);
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

fn posted_blocks(cx: &TestAppContext) -> Option<Vec<conversations::Block>> {
    let sent = cx
        .host()
        .requests::<Submit<::conversations::Conversations>>();
    sent.into_iter().rev().find_map(|op| match op {
        conversations::Op::Post { blocks, .. } => Some(blocks),
        _ => None,
    })
}

#[test]
fn the_composers_lock_armors_what_is_typed_to_the_picked_people_and_this_device() {
    let keys = vec![live(10, &theirs()), live(7, &mine())];
    let (mut cx, _view) = served(vec![row(1, 7, "hello")], keys, false);
    cx.simulate_click("draft-general/armor");
    cx.run_until_parked();
    assert!(cx.has_text(words::ARMOR_HOW), "{:?}", cx.texts());
    assert!(
        cx.find("chat-armor-person-8").is_none(),
        "an agent is not offered"
    );
    assert!(cx.has_text(&words::armor_devices(1)), "{:?}", cx.texts());
    cx.simulate_click("chat-armor-person-10");
    cx.simulate_input("chat-armor-text", VALUE);
    cx.simulate_click("chat-armor-send");
    cx.run_until_parked();
    let blocks = posted_blocks(&cx).expect("the armor was posted");
    let found = armored::armored(&blocks).expect("the post reads as armored");
    assert_eq!(found.recipients, vec![10]);
    let file = delivery::armor::dearmor(found.armor).unwrap();
    for device in [theirs(), mine()] {
        let opened = delivery::age::open(&device.secret, &file).unwrap();
        assert_eq!(opened, VALUE.as_bytes());
    }
    assert!(
        !format!("{blocks:?}").contains(VALUE),
        "chat holds only the armor"
    );
    assert!(
        !cx.has_text(words::ARMOR_HOW),
        "the dialog closes once it went"
    );
}

#[test]
fn a_person_with_no_device_key_cannot_be_picked() {
    let (mut cx, view) = served(vec![row(1, 7, "hello")], Vec::new(), false);
    cx.simulate_click("draft-general/armor");
    cx.run_until_parked();
    assert!(cx.has_text(words::ARMOR_NO_KEY), "{:?}", cx.texts());
    cx.simulate_input("chat-armor-text", VALUE);
    cx.update(&view, |chat, _, cx| {
        chat.pick_armored(10);
        chat.submit_armor(cx);
    });
    cx.run_until_parked();
    view.read(|chat| {
        let asking = chat.armor.ask.as_ref().expect("the dialog stays open");
        assert!(asking.picked.is_empty(), "a keyless person is not picked");
    });
    assert!(posted_blocks(&cx).is_none(), "nothing went");
}

#[test]
fn an_armored_message_opens_in_place_where_it_was_sealed_to() {
    for touch in [false, true] {
        let body = sealed_to(&[mine(), theirs()], &[7]);
        let rows = vec![row(1, 7, "hello"), parsed_row(3, 10, &body)];
        let (mut cx, _view) = served(rows, Vec::new(), touch);
        let title = words::armored_for(words::ARMOR_YOU);
        assert!(cx.has_text(&title), "{:?}", cx.texts());
        assert!(!cx.has_text(VALUE));
        cx.simulate_click("chat-message-m3-armor-open");
        cx.run_until_parked();
        assert!(cx.has_text(VALUE), "{:?}", cx.texts());
        cx.simulate_click("chat-message-m3-armor-copy-text");
        cx.run_until_parked();
        let copied = cx.host().requests::<ClipboardWrite>();
        assert_eq!(copied.last().map(String::as_str), Some(VALUE));
        cx.simulate_click("chat-message-m3-armor-hide");
        cx.run_until_parked();
        assert!(!cx.has_text(VALUE), "Hide closes it again");
    }
}

#[test]
fn armor_sealed_to_another_device_says_so() {
    let body = sealed_to(&[theirs()], &[7]);
    let rows = vec![row(1, 7, "hello"), parsed_row(3, 10, &body)];
    let (mut cx, _view) = served(rows, Vec::new(), false);
    cx.simulate_click("chat-message-m3-armor-open");
    cx.run_until_parked();
    assert!(cx.has_text(words::ARMOR_ELSEWHERE), "{:?}", cx.texts());
    assert!(!cx.has_text(VALUE));
}

#[test]
fn armor_for_someone_else_stays_closed_and_copies_as_armor() {
    let body = sealed_to(&[theirs()], &[10]);
    let rows = vec![row(1, 7, "hello"), parsed_row(3, 10, &body)];
    let (mut cx, _view) = served(rows, Vec::new(), false);
    assert!(cx.has_text(&words::armored_for("ada")), "{:?}", cx.texts());
    assert!(cx.has_text(words::ARMOR_THEIRS));
    assert!(cx.find("chat-message-m3-armor-open").is_none());
    cx.simulate_click("chat-message-m3-armor-copy");
    cx.run_until_parked();
    let copied = cx.host().requests::<ClipboardWrite>();
    let armor = copied.last().expect("the armor was copied");
    assert!(armor.ends_with("-----END AGE ENCRYPTED FILE-----\n"));
    let file = delivery::armor::dearmor(armor).unwrap();
    let opened = delivery::age::open(&theirs().secret, &file).unwrap();
    assert_eq!(opened, VALUE.as_bytes());
}

#[test]
fn back_leaves_an_armoring_that_is_sealing_open() {
    let keys = vec![live(10, &theirs())];
    let (mut cx, view) = served(vec![row(1, 7, "hello")], keys, false);
    cx.simulate_click("draft-general/armor");
    cx.run_until_parked();
    cx.update(&view, |chat, _, cx| {
        chat.armor.ask.as_mut().unwrap().busy = true;
        chat.back(cx);
    });
    view.read(|chat| {
        assert!(
            chat.armor.ask.is_some(),
            "a sealing ask stays until it lands"
        )
    });
    cx.update(&view, |chat, _, cx| {
        chat.armor.ask.as_mut().unwrap().busy = false;
        chat.back(cx);
    });
    view.read(|chat| assert!(chat.armor.ask.is_none(), "an idle ask closes"));
}

#[test]
fn armor_under_words_of_its_own_draws_as_the_message_it_is() {
    let to = [delivery::age::Recipient {
        key: theirs().public,
        ephemeral_secret: [10; 32],
    }];
    let file = delivery::age::seal(&to, &[1; 16], &[2; 16], VALUE.as_bytes()).unwrap();
    let armor = delivery::armor::armor(&file);
    let body = format!(
        "decrypt with your yubikey, <@10>:\n\n```text\n{}\n```",
        armor.trim_end()
    );
    let rows = vec![row(1, 7, "hello"), parsed_row(3, 7, &body)];
    let (cx, _view) = served(rows, Vec::new(), false);
    assert!(cx.find("chat-message-m3-armor").is_none(), "no card");
    let texts = cx.texts();
    assert!(
        texts.iter().any(|text| text.contains("yubikey")),
        "the author's words stay: {texts:?}"
    );
}
