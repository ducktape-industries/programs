//! The accessories an embedder draws beside messages: the batches the view asks them in, the slot
//! each lands in, and the press it tells back.
use super::kept_drafts::{sent, typed};
use super::*;
use conversations::frame::{
    ACCESSORIES, ACCESSORY_ACT, Accessories, AccessoriesAsk, Accessory, AccessoryAct, Given, NOTES,
    Notes, Piece, Slot, Tone,
};
use view::methods::{FrameAsk, FrameAsking, FrameTell, Framing, FramingGiven};

fn told(cx: &mut TestAppContext) -> Rc<RefCell<Vec<FrameAsking>>> {
    let told = Rc::new(RefCell::new(Vec::new()));
    let heard = told.clone();
    cx.host().handle::<FrameTell>(move |asking| {
        heard.borrow_mut().push(asking);
        Ok(())
    });
    told
}

fn offered(cx: &mut TestAppContext, notes: u64, accessories: u64) {
    let given = conversations::frame::encode(&Given {
        notes,
        accessories,
        ..Given::default()
    });
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn mark(message: &str, slot: Slot) -> Accessory {
    Accessory {
        message: message.into(),
        slot,
        pieces: vec![Piece::Text("sent".into())],
        hint: "Delivered".into(),
        action: None,
    }
}

fn answer(asking: &FrameAsking, silent_at: Option<u64>) -> Vec<u8> {
    if asking.kind == NOTES {
        return conversations::frame::encode(&Notes {
            notes: vec![("m1".into(), "an older line".into())],
        });
    }
    if asking.kind != ACCESSORIES {
        return Vec::new();
    }
    let ask: AccessoriesAsk =
        conversations::frame::decode(&asking.body).expect("an accessories ask decodes");
    if silent_at == Some(ask.batch) {
        return conversations::frame::encode(&Accessories::default());
    }
    let items = (ask.messages.iter())
        .flat_map(|message| {
            let under = Accessory {
                message: message.clone(),
                slot: Slot::Under,
                pieces: vec![
                    Piece::State {
                        text: format!("batch {}", ask.batch),
                        tone: Tone::Warning,
                    },
                    Piece::Link {
                        text: "a link of its own".into(),
                        href: "duck://testnet-0a1b2c3d/chat/general".into(),
                    },
                ],
                hint: "Why".into(),
                action: Some("why".into()),
            };
            [
                mark(message, Slot::Byline),
                mark(message, Slot::Gutter),
                under,
            ]
        })
        .collect();
    conversations::frame::encode(&Accessories { items })
}

fn embedder(cx: &mut TestAppContext, silent_at: Option<u64>) -> Rc<RefCell<Vec<FrameAsking>>> {
    let asks = Rc::new(RefCell::new(Vec::new()));
    let heard = asks.clone();
    cx.host().handle::<FrameAsk>(move |asking| {
        let answered = answer(&asking, silent_at);
        heard.borrow_mut().push(asking);
        Ok(answered)
    });
    asks
}

fn accessories_asked(asks: &[FrameAsking]) -> Vec<AccessoriesAsk> {
    (asks.iter())
        .filter(|asking| asking.kind == ACCESSORIES)
        .map(|asking| {
            conversations::frame::decode(&asking.body).expect("an accessories ask decodes")
        })
        .collect()
}

fn acts_told(told: &[FrameAsking]) -> Vec<AccessoryAct> {
    (told.iter())
        .filter(|asking| asking.kind == ACCESSORY_ACT)
        .map(|asking| conversations::frame::decode(&asking.body).expect("a press decodes"))
        .collect()
}

fn drawn_in_their_slots(cx: &TestAppContext) {
    for id in ["m1", "m2", "m3"] {
        let byline = cx.find(&format!("chat-message-{id}-accessory-byline"));
        let gutter = cx.find(&format!("chat-message-{id}-accessory-gutter"));
        assert_ne!(
            byline.is_some(),
            gutter.is_some(),
            "{id} wears its mark once, where its row has room"
        );
        let under = cx.find(&format!("chat-message-{id}-accessory-under"));
        assert!(under.is_some(), "{id}");
    }
}

fn elsewhere() -> String {
    let at = Address::of_root_key("ducktape-industries/pages page 7").expect("a page's address");
    conversations::link::path(&at, None).join("/")
}

#[test]
fn an_embedder_that_offers_accessories_is_asked_the_rows_held_and_each_lands_in_its_slot() {
    let mut heard = None;
    let mut asked = None;
    let (mut cx, _view, _) = opened_with(|cx| {
        heard = Some(told(cx));
        asked = Some(embedder(cx, None));
    });
    let heard = heard.expect("what the frame tells is heard");
    let asked = asked.expect("the frame's asks are answered");
    offered(&mut cx, 1, 1);
    let asks = accessories_asked(&asked.borrow());
    let first = AccessoriesAsk {
        at: at(),
        batch: 1,
        slots: vec![Slot::Byline, Slot::Gutter, Slot::Under],
        messages: vec!["m1".into(), "m2".into(), "m3".into()],
    };
    assert_eq!(asks.first(), Some(&first));
    assert!(asks.iter().all(|ask| ask.batch == 1), "{asks:?}");
    drawn_in_their_slots(&cx);
    assert!(cx.has_text("batch 1"), "{:?}", cx.texts());
    assert!(
        !cx.has_text("a link of its own"),
        "a slot is one target, so a link in it is not drawn"
    );
    cx.simulate_click("chat-message-m2-accessory-under");
    cx.run_until_parked();
    let press = AccessoryAct {
        at: at(),
        batch: 1,
        message: "m2".into(),
        action: "why".into(),
    };
    assert_eq!(acts_told(&heard.borrow()), [press]);
}

#[test]
fn a_batch_starts_when_the_place_opens_or_the_revision_moves_and_an_older_ones_answer_is_dropped() {
    let (mut cx, _view, _) = opened_with(|cx| {
        let _ = told(cx);
        cx.host().never::<FrameAsk>();
    });
    offered(&mut cx, 0, 1);
    cx.host().stream::<HostRoute>().send(elsewhere());
    cx.run_until_parked();
    cx.host().stream::<HostRoute>().send(route());
    cx.run_until_parked();
    offered(&mut cx, 0, 2);
    let held = accessories_asked(&cx.host().requests::<FrameAsk>());
    let mut batches: Vec<u64> = held.iter().map(|ask| ask.batch).collect();
    batches.dedup();
    assert!(batches.len() >= 4, "{batches:?}");
    assert!(
        batches.windows(2).all(|pair| pair[0] < pair[1]),
        "a batch number is never used again: {batches:?}"
    );
    let newest = batches.last().copied();
    let _ = embedder(&mut cx, newest);
    cx.host().answer_held::<FrameAsk>();
    cx.run_until_parked();
    let lingering: Vec<String> = (cx.texts().into_iter())
        .filter(|text| text.starts_with("batch "))
        .collect();
    assert!(
        lingering.is_empty(),
        "only the batch on screen is taken, and it answered none: {lingering:?}"
    );
}

#[test]
fn an_embedder_that_offers_none_is_asked_its_notes_and_one_that_offers_them_is_not() {
    let mut asked = None;
    let (mut cx, _view, _) = opened_with(|cx| {
        let _ = told(cx);
        asked = Some(embedder(cx, None));
    });
    let asked = asked.expect("the frame's asks are answered");
    let notes_asked =
        |asked: &[FrameAsking]| asked.iter().filter(|asking| asking.kind == NOTES).count();
    offered(&mut cx, 1, 0);
    assert_eq!(notes_asked(&asked.borrow()), 1);
    assert!(accessories_asked(&asked.borrow()).is_empty());
    assert!(cx.has_text("an older line"), "{:?}", cx.texts());
    offered(&mut cx, 2, 1);
    assert_eq!(
        notes_asked(&asked.borrow()),
        1,
        "an embedder that offers accessories is not asked its notes"
    );
    assert!(!accessories_asked(&asked.borrow()).is_empty());
    assert!(
        !cx.has_text("an older line"),
        "a row never wears a note and an accessory"
    );
    assert!(cx.has_text("batch 1"), "{:?}", cx.texts());
}

#[test]
fn a_place_with_no_rows_still_starts_its_batch() {
    let talk = Talk::new();
    talk.rows.borrow_mut().clear();
    let mut asked = None;
    let (mut cx, _view, _) = open_on(talk, |cx| {
        let _ = told(cx);
        asked = Some(embedder(cx, None));
    });
    let asked = asked.expect("the frame's asks are answered");
    offered(&mut cx, 0, 1);
    let asks = accessories_asked(&asked.borrow());
    let empty = AccessoriesAsk {
        at: at(),
        batch: 1,
        slots: vec![Slot::Byline, Slot::Gutter, Slot::Under],
        messages: Vec::new(),
    };
    assert_eq!(asks, [empty]);
}

#[test]
fn on_a_phone_the_accessories_land_in_the_same_slots_and_a_press_is_told() {
    let mut heard = None;
    let (mut cx, _view, _) = opened_with(|cx| {
        heard = Some(told(cx));
        let _ = embedder(cx, None);
    });
    let heard = heard.expect("what the frame tells is heard");
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    offered(&mut cx, 0, 1);
    drawn_in_their_slots(&cx);
    cx.simulate_click("chat-message-m2-accessory-under");
    cx.run_until_parked();
    let press = AccessoryAct {
        at: at(),
        batch: 1,
        message: "m2".into(),
        action: "why".into(),
    };
    assert_eq!(acts_told(&heard.borrow()), [press]);
}

fn holds_posts(cx: &mut TestAppContext, accessories: u64) {
    let given = conversations::frame::encode(&Given {
        posts: true,
        accessories,
        ..Given::default()
    });
    cx.host().stream::<FramingGiven>().send(Framing {
        given,
        hears: true,
        ..Framing::default()
    });
    cx.run_until_parked();
}

#[test]
fn a_line_under_a_post_its_embedder_holds_stands_for_the_dots_and_a_press_names_that_post() {
    let mut heard = None;
    let (mut cx, view, _) = opened_with(|cx| {
        heard = Some(told(cx));
        cx.host().never::<FrameAsk>();
    });
    let heard = heard.expect("what the frame tells is heard");
    holds_posts(&mut cx, 0);
    for said in ["first", "second"] {
        typed(&mut cx, said);
        sent(&mut cx);
    }
    let ids = waiting_ids(&view);
    assert_eq!(ids.len(), 2, "{ids:?}");
    let sending = |cx: &TestAppContext, id: &str| {
        let dots = format!("delivery-{id}-sending");
        cx.find(&dots).is_some()
    };
    assert!(ids.iter().all(|id| sending(&cx, id)));

    embedder(&mut cx, None);
    holds_posts(&mut cx, 1);
    for id in &ids {
        assert!(!sending(&cx, id), "{id}");
        cx.simulate_click(&format!("chat-message-{id}-accessory-under"));
        cx.run_until_parked();
    }
    let pressed: Vec<String> = (acts_told(&heard.borrow()).into_iter())
        .map(|act| act.message)
        .collect();
    assert_eq!(pressed, ids);
}
