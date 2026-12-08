//! Armored data in a room (J-840): an armored message opens in place on press only where it was
//! sealed to, its armor copyable by anyone; the composer offers no way to write one.
use super::*;

use mls_view::Agreement;
use view::methods::{ClipboardWrite, StoreSecretGet};

const VALUE: &str = "sk-live-123";

fn mine() -> Agreement {
    Agreement::of([3; 32])
}

fn theirs() -> Agreement {
    Agreement::of([4; 32])
}

fn sealed_to(devices: &[Agreement], recipients: &[u64]) -> String {
    let to: Vec<delivery::age::Recipient> = (devices.iter().zip(10u8..))
        .map(|(device, seed)| delivery::age::Recipient {
            key: device.public,
            ephemeral_secret: [seed; 32],
        })
        .collect();
    let file = delivery::age::seal(&to, &[1; 16], &[2; 16], VALUE.as_bytes()).unwrap();
    let named: Vec<String> = recipients
        .iter()
        .map(|account| format!("<@{account}>"))
        .collect();
    format!(
        "{}\n\n```text\n{}\n```",
        words::armored_for(&named.join(", ")),
        delivery::armor::armor(&file).trim_end()
    )
}

fn served(rows: Vec<MsgRow>, touch: bool) -> (TestAppContext, Entity<Chat>) {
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
            identity::Query::Devices { .. } => identity::Reply::Devices(page(Vec::new())),
            identity::Query::Device { .. } => identity::Reply::Device(None),
            query => panic!("unexpected identity query: {query:?}"),
        })
    });
    cx.host()
        .stream::<Changes<::conversations::Conversations>>()
        .send(block(4, posted("general")));
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn the_composer_offers_no_lock_on_either_layout() {
    for touch in [false, true] {
        let (cx, _view) = served(vec![row(1, 7, "hello")], touch);
        assert!(
            cx.find("draft-general/attach").is_some(),
            "{:?}",
            cx.texts()
        );
        assert!(cx.find("draft-general/armor").is_none(), "the lock is gone");
    }
}

#[test]
fn an_armored_message_opens_in_place_where_it_was_sealed_to() {
    for touch in [false, true] {
        let body = sealed_to(&[mine(), theirs()], &[7]);
        let rows = vec![row(1, 7, "hello"), parsed_row(3, 10, &body)];
        let (mut cx, _view) = served(rows, touch);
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
    let (mut cx, _view) = served(rows, false);
    cx.simulate_click("chat-message-m3-armor-open");
    cx.run_until_parked();
    assert!(cx.has_text(words::ARMOR_ELSEWHERE), "{:?}", cx.texts());
    assert!(!cx.has_text(VALUE));
}

#[test]
fn armor_for_someone_else_stays_closed_and_copies_as_armor() {
    let body = sealed_to(&[theirs()], &[10]);
    let rows = vec![row(1, 7, "hello"), parsed_row(3, 10, &body)];
    let (mut cx, _view) = served(rows, false);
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
    let (cx, _view) = served(rows, false);
    assert!(cx.find("chat-message-m3-armor").is_none(), "no card");
    let texts = cx.texts();
    assert!(
        texts.iter().any(|text| text.contains("yubikey")),
        "the author's words stay: {texts:?}"
    );
}
