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
    linked_telling(Rc::new(RefCell::new(deliveries())))
}

fn linked_telling(
    told: Rc<RefCell<Vec<(String, ::chat::PeerDelivery)>>>,
) -> (TestAppContext, Entity<Chat>) {
    opened_with(|cx| {
        answer_both(&cx.host(), move |query| {
            Ok(match query {
                Asked::Chat(Query::Peer { channel_id }) => {
                    Answer::Chat(Reply::Peer(Some(::chat::Peer {
                        link: 1,
                        channel_id,
                    })))
                }
                Asked::Chat(Query::Deliveries { message_ids, .. }) => {
                    let told = told.borrow();
                    let asked = told.iter().filter(|(id, _)| message_ids.contains(id));
                    Answer::Chat(Reply::Deliveries(asked.cloned().collect()))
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
    assert!(given.accessories > 0, "the room is linked");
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
fn what_chat_read_of_the_deliveries_answers_each_ask_until_one_is_told_of_otherwise() {
    let told = Rc::new(RefCell::new(deliveries()));
    let (mut cx, _view) = linked_telling(told.clone());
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
    let node = cx.host().stand::<::chat::Chat>();
    node.moved();
    cx.run_until_parked();
    assert_eq!(revision(&cx), before, "no post got anywhere else");
    told.borrow_mut()[1].1 = ::chat::PeerDelivery::Delivered;
    node.moved();
    cx.run_until_parked();
    assert!(revision(&cx) > before, "the frame asks again");
    let again = asked(&mut cx, ROOM, 13, 3);
    assert_eq!(again.items.last(), Some(&reason_open()));
    let sent = beside("m2", crate::words::SENT_ON_MARK, crate::words::SENT_ON);
    assert!(
        sent.iter().all(|mark| again.items.contains(mark)),
        "{again:?}"
    );
    assert_eq!(deliveries_read(&cx), 1, "asked once and followed");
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

fn link() -> crosspond::Link {
    crosspond::Link {
        network: [0x30; 32],
        peer: Some(1),
        name: "tls".into(),
        epoch_length: 64,
        trusted: 1,
        header: None,
        next_in: 0,
        next_out: 0,
        refused: None,
        closed: false,
        validators: Vec::new(),
    }
}

#[test]
fn a_post_names_its_network_only_where_crosspond_names_the_link_it_went_over() {
    let (mut cx, _view) = opened_with(|cx| {
        cx.host()
            .handle::<Ask<crosspond::Crosspond>>(|query| match query {
                crosspond::Query::Link { link: 4 } => Ok(crosspond::Reply::Link(Some(link()))),
                crosspond::Query::Link { .. } => Ok(crosspond::Reply::Link(None)),
                query => panic!("unexpected crosspond query: {query:?}"),
            });
        answer_both(&cx.host(), |query| {
            Ok(match query {
                Asked::Chat(Query::Peer { channel_id }) => {
                    let peer = ::chat::Peer {
                        link: 4,
                        channel_id,
                    };
                    Answer::Chat(Reply::Peer(Some(peer)))
                }
                Asked::Chat(Query::Deliveries { .. }) => {
                    let told = ["m1", "m2", "m3"];
                    let told = told.map(|id| (id.to_owned(), ::chat::PeerDelivery::Delivered));
                    Answer::Chat(Reply::Deliveries(told.to_vec()))
                }
                Asked::Chat(Query::DeliveredOver { .. }) => {
                    Answer::Chat(Reply::DeliveredOver(vec![
                        ("m1".into(), 4),
                        ("m2".into(), 9),
                    ]))
                }
                query => chat_reply(query),
            })
        });
    });
    let answered = asked_slots(&mut cx, ROOM, (10, 1), &[Slot::Byline]);
    let said: Vec<Vec<Piece>> = answered.items.into_iter().map(|item| item.pieces).collect();
    let alone = vec![Piece::Text(crate::words::SENT_ON_MARK.into())];
    assert_eq!(
        said,
        [vec![Piece::Text("↗ tls".into())], alone.clone(), alone],
        "a link crosspond does not name, and a post chat kept no link of, wear the mark alone"
    );
}
