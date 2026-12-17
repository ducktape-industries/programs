//! What chat answers conversations-view about the posts it sent on to a linked network: each
//! delivery's accessories, a batch per screen, and the reason a press opens.
use super::*;
use conversations::frame::{
    self as talk, ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, Accessory, AccessoryAct,
    NOTES, Notes, NotesAsk, Piece, Slot, Tone,
};
use view::methods::{FrameAnswer, FrameAnswering};

const ROOM: &str = "chat-room-frame";
const THREAD: &str = "chat-thread-frame";
const SLOTS: [Slot; 3] = [Slot::Byline, Slot::Gutter, Slot::Under];

fn refusal() -> abi::Refusal {
    abi::Refusal::new(::program::code::UNAUTHORIZED, "no port")
}

fn deliveries() -> Vec<(String, ::chat::PeerDelivery)> {
    vec![
        ("m1".into(), ::chat::PeerDelivery::Delivered),
        ("m2".into(), ::chat::PeerDelivery::Owed),
        ("m3".into(), ::chat::PeerDelivery::Refused(refusal())),
    ]
}

fn linked() -> (TestAppContext, Entity<Chat>) {
    opened_with(|cx| {
        answer_both(&cx.host(), |query| {
            Ok(match query {
                Asked::Chat(Query::Peer { channel_id }) => {
                    Answer::Chat(Reply::Peer(Some(::chat::Peer {
                        link: 1,
                        channel_id,
                    })))
                }
                Asked::Chat(Query::Deliveries { message_ids, .. }) => {
                    let told = deliveries()
                        .into_iter()
                        .filter(|(message, _)| message_ids.contains(message));
                    Answer::Chat(Reply::Deliveries(told.collect()))
                }
                Asked::Chat(Query::DeliveredOver { .. }) => {
                    Answer::Chat(Reply::DeliveredOver(Vec::new()))
                }
                query => chat_reply(query),
            })
        });
    })
}

fn at(thread: Option<u64>) -> conversations::Address {
    crate::place::in_thread("general", thread)
}

fn asked_slots(
    cx: &mut TestAppContext,
    frame: &str,
    (ask, batch): (u64, u64),
    slots: &[Slot],
) -> Accessories {
    let thread = match frame {
        THREAD => Some(2),
        _ => None,
    };
    let body = talk::encode(&AccessoriesAsk {
        at: at(thread),
        batch,
        slots: slots.to_vec(),
        messages: vec!["m1".into(), "m2".into(), "m3".into(), "m4".into()],
    });
    cx.simulate_frame_ask(frame, Some(ask), ACCESSORIES, body);
    cx.run_until_parked();
    let answers = cx.host().requests::<FrameAnswer>();
    let found = answers.into_iter().find(|answer| answer.ask == ask);
    let FrameAnswering { body, .. } = found.expect("chat answers the accessories");
    talk::decode::<Accessories>(&body).expect("the accessories decode")
}

fn asked(cx: &mut TestAppContext, frame: &str, ask: u64, batch: u64) -> Accessories {
    asked_slots(cx, frame, (ask, batch), &SLOTS)
}

fn pressed(cx: &mut TestAppContext, frame: &str, batch: u64) {
    pressed_on(cx, frame, batch, "m3");
}

fn pressed_on(cx: &mut TestAppContext, frame: &str, batch: u64, message: &str) {
    let thread = match frame {
        THREAD => Some(2),
        _ => None,
    };
    let body = talk::encode(&AccessoryAct {
        at: at(thread),
        batch,
        message: message.into(),
        action: crate::delivered::DETAIL.into(),
    });
    cx.simulate_frame_ask(frame, None, ACCESSORY_ACT, body);
    cx.run_until_parked();
}

fn revision(cx: &TestAppContext) -> u64 {
    super::frame::given(cx).accessories
}

fn beside(message: &str, mark: &str, hint: &str) -> [Accessory; 2] {
    [Slot::Byline, Slot::Gutter].map(|slot| Accessory {
        message: message.into(),
        slot,
        pieces: vec![Piece::Text(mark.into())],
        hint: hint.into(),
        action: Some(crate::delivered::DETAIL.into()),
    })
}

fn refused(said: Vec<Piece>) -> Accessory {
    let state = Piece::State {
        text: crate::words::NOT_DELIVERED.into(),
        tone: Tone::Warning,
    };
    Accessory {
        message: "m3".into(),
        slot: Slot::Under,
        pieces: std::iter::once(state).chain(said).collect(),
        hint: crate::words::NOT_DELIVERED_HINT.into(),
        action: Some(crate::delivered::DETAIL.into()),
    }
}

fn meaning_of_m1() -> Accessory {
    Accessory {
        message: "m1".into(),
        slot: Slot::Under,
        pieces: vec![Piece::Text(crate::words::SENT_ON.into())],
        hint: String::new(),
        action: Some(crate::delivered::DETAIL.into()),
    }
}

fn reason_shut() -> Accessory {
    refused(vec![Piece::Text(crate::words::SHOW_REASON.into())])
}

fn reason_open() -> Accessory {
    refused(vec![
        Piece::Text(refusal().sentence.to_string()),
        Piece::Text(crate::words::HIDE_REASON.into()),
    ])
}

#[test]
fn a_linked_rooms_posts_wear_where_they_got_to_in_the_slots_the_frame_places() {
    let (mut cx, _view) = linked();
    let given = super::frame::given(&cx);
    assert!(given.accessories > 0, "an open room may be linked");
    assert_eq!(
        given.accessories, given.notes,
        "a frame that knows no accessories asks the same revision's notes"
    );
    let answered = asked(&mut cx, ROOM, 10, 1);
    let delivered = beside("m1", crate::words::SENT_ON_MARK, crate::words::SENT_ON);
    let owed = beside("m2", crate::words::OWED_MARK, crate::words::OWED);
    let mut items = Vec::new();
    items.extend(delivered);
    items.extend(owed);
    items.push(reason_shut());
    assert_eq!(answered, Accessories { items });
    let under_alone = asked_slots(&mut cx, ROOM, (11, 1), &[Slot::Under]);
    assert_eq!(
        under_alone,
        Accessories {
            items: vec![reason_shut()]
        }
    );
}

#[test]
fn a_room_linked_to_no_network_offers_no_accessories() {
    let (mut cx, _view) = opened();
    let answered = asked(&mut cx, ROOM, 10, 1);
    assert_eq!(answered, Accessories::default());
    assert_eq!(revision(&cx), 0, "the frame is asked nothing more");
}

#[test]
fn a_press_opens_a_refused_posts_reason_only_for_the_batch_that_screen_shows() {
    let (mut cx, _view) = linked();
    let _ = asked(&mut cx, ROOM, 10, 1);
    let before = revision(&cx);
    pressed(&mut cx, ROOM, 9);
    assert_eq!(revision(&cx), before, "a batch the room never asked");
    pressed(&mut cx, ROOM, 1);
    let opened = revision(&cx);
    assert!(opened > before, "the frame asks again");
    let answered = asked(&mut cx, ROOM, 11, 2);
    assert_eq!(answered.items.last(), Some(&reason_open()));
    pressed(&mut cx, ROOM, 1);
    assert_eq!(revision(&cx), opened, "the batch the room showed before");
    pressed(&mut cx, ROOM, 2);
    assert!(revision(&cx) > opened);
    let answered = asked(&mut cx, ROOM, 12, 3);
    assert_eq!(answered.items.last(), Some(&reason_shut()));
}

#[test]
fn the_room_and_the_thread_beside_it_keep_their_batches_apart() {
    let (mut cx, _view) = linked();
    super::frame::thread_beside(&mut cx, 2);
    let _ = asked(&mut cx, ROOM, 10, 1);
    let _ = asked(&mut cx, THREAD, 11, 7);
    let before = revision(&cx);
    pressed(&mut cx, THREAD, 1);
    pressed(&mut cx, ROOM, 7);
    assert_eq!(
        revision(&cx),
        before,
        "a screen's press is never run for the other screen's batch"
    );
    pressed(&mut cx, THREAD, 7);
    assert!(revision(&cx) > before);
    let answered = asked(&mut cx, ROOM, 12, 2);
    assert_eq!(
        answered.items.last(),
        Some(&reason_open()),
        "the reason is the post's, whichever screen opened it"
    );
}

#[test]
fn a_room_opened_again_hands_a_revision_it_never_handed() {
    let (mut cx, view) = linked();
    let first = revision(&cx);
    home(&mut cx, &view);
    cx.update(&view, |chat, _, cx| chat.open_at("general".into(), 0, cx));
    cx.run_until_parked();
    assert!(revision(&cx) > first);
}

#[test]
fn a_frame_that_knows_no_accessories_is_still_answered_its_notes() {
    let (mut cx, _view) = linked();
    let notes = talk::encode(&NotesAsk {
        at: at(None),
        messages: vec!["m1".into(), "m3".into()],
    });
    cx.simulate_frame_ask(ROOM, Some(5), NOTES, notes);
    cx.run_until_parked();
    let answers = cx.host().requests::<FrameAnswer>();
    let found = answers.into_iter().find(|answer| answer.ask == 5);
    let FrameAnswering { body, .. } = found.expect("chat answers the notes");
    let lines = deliveries()
        .into_iter()
        .filter(|(message, _)| message != "m2")
        .map(|(message, delivery)| (message, crate::words::delivery(&delivery)))
        .collect();
    assert_eq!(talk::decode::<Notes>(&body), Some(Notes { notes: lines }));
}

fn deliveries_read(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<::chat::Chat>>();
    let read = (asked.iter()).filter(|query| matches!(query, Query::Deliveries { .. }));
    read.count()
}

#[test]
fn what_chat_read_of_the_deliveries_answers_each_ask_until_a_block_writes_the_rooms_link() {
    let (mut cx, _view) = linked();
    super::frame::thread_beside(&mut cx, 2);
    let _ = asked(&mut cx, ROOM, 10, 1);
    let _ = asked(&mut cx, THREAD, 11, 1);
    pressed(&mut cx, ROOM, 1);
    let opened = asked(&mut cx, ROOM, 12, 2);
    assert_eq!(opened.items.last(), Some(&reason_open()));
    assert_eq!(
        deliveries_read(&cx),
        1,
        "a press and the other screen are answered from what chat read"
    );
    let before = revision(&cx);
    let link = chat::tables::PEERS.key(&"general".to_owned());
    let changes = cx.host().stream::<Changes<::chat::Chat>>();
    changes.send(block(9, vec![link]));
    cx.run_until_parked();
    assert!(revision(&cx) > before, "the frame asks again");
    let again = asked(&mut cx, ROOM, 13, 3);
    assert_eq!(again.items.last(), Some(&reason_open()));
    assert_eq!(deliveries_read(&cx), 2);
}

#[test]
fn a_press_on_a_mark_says_under_the_post_what_it_means_until_it_is_pressed_again() {
    let (mut cx, _view) = linked();
    let _ = asked(&mut cx, ROOM, 10, 1);
    pressed_on(&mut cx, ROOM, 1, "m1");
    let answered = asked(&mut cx, ROOM, 11, 2);
    assert_eq!(answered.items.get(2), Some(&meaning_of_m1()));
    pressed_on(&mut cx, ROOM, 2, "m1");
    let answered = asked(&mut cx, ROOM, 12, 3);
    assert!(!answered.items.contains(&meaning_of_m1()), "{answered:?}");
}

#[test]
fn a_post_the_other_network_took_names_that_network_beside_the_time_and_in_its_meaning() {
    let outcome = crate::delivered::Outcome {
        delivery: ::chat::PeerDelivery::Delivered,
        over: Some("tls".into()),
    };
    let drawn = crate::delivered::accessories("m1", &outcome, true, &SLOTS);
    let said: Vec<(Slot, Vec<Piece>, String)> = (drawn.into_iter())
        .map(|accessory| (accessory.slot, accessory.pieces, accessory.hint))
        .collect();
    let meaning = "tls took this message".to_owned();
    assert_eq!(
        said,
        [
            (
                Slot::Byline,
                vec![Piece::Text("↗ tls".into())],
                meaning.clone()
            ),
            (Slot::Gutter, vec![Piece::Text("↗".into())], meaning.clone()),
            (Slot::Under, vec![Piece::Text(meaning)], String::new()),
        ]
    );
}

#[test]
fn what_chat_learns_of_a_post_names_only_a_link_crosspond_named_and_keeps_each_name_it_read() {
    let mut sent_on = crate::delivered::SentOn::default();
    let asked = ["m1".to_owned(), "m2".to_owned(), "m3".to_owned()];
    let read = crate::queries::Deliveries {
        told: vec![
            ("m1".into(), ::chat::PeerDelivery::Delivered),
            ("m2".into(), ::chat::PeerDelivery::Delivered),
            ("m3".into(), ::chat::PeerDelivery::Delivered),
        ],
        over: vec![("m1".into(), 4), ("m2".into(), 9)],
        named: std::collections::BTreeMap::from([(4, "tls".to_owned())]),
    };
    let written = sent_on.written();
    sent_on.learn(written, &asked, read);
    let told = sent_on.told(&asked).into_iter();
    let over: Vec<Option<String>> = told.map(|(_, outcome)| outcome.over).collect();
    assert_eq!(
        over,
        [Some("tls".to_owned()), None, None],
        "a link crosspond does not name, and a post chat kept no link of, wear the mark alone"
    );
    assert_eq!(sent_on.named(), std::collections::BTreeSet::from([4]));
}
