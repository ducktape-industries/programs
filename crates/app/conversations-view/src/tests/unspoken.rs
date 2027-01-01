//! A room nobody has spoken in: a scene stands in its pane until someone does, and in no page of
//! another's.
use super::*;
use crate::words;
use conversations::frame::{Given, Piece, ROWS, Row, Rows, RowsAsk, encode};
use view::methods::{FrameAsk, FrameLayout};

const SCENE: &str = "chat-unspoken";

fn silent(touch: bool, access: Access) -> (TestAppContext, Talk) {
    let talk = Talk::new();
    talk.rows.borrow_mut().clear();
    *talk.access.borrow_mut() = Some(access);
    let (mut cx, _, talk) = open_on(talk, |_| {});
    cx.simulate_touch(touch);
    cx.run_until_parked();
    (cx, talk)
}

#[test]
fn a_room_nobody_spoke_in_shows_a_scene_until_a_message_comes() {
    for touch in [false, true] {
        let (mut cx, talk) = silent(touch, Access::OPEN);
        assert!(cx.find(SCENE).is_some(), "{:?}", cx.texts());
        assert!(cx.has_text(&words::NO_MESSAGES));
        assert!(cx.has_text(&words::SAY_THE_FIRST_THING));
        talk.rows.borrow_mut().extend(rows());
        moved(&mut cx);
        assert!(cx.has_text("a third"), "{:?}", cx.texts());
        assert!(cx.find(SCENE).is_none());
    }
}

#[test]
fn someone_who_may_not_speak_is_not_asked_to() {
    let closed = Access {
        posting: conversations::Posting::Closed,
        ..Access::OPEN
    };
    let (cx, _) = silent(false, closed);
    assert!(cx.has_text(&words::NOTHING_SAID), "{:?}", cx.texts());
    assert!(!cx.has_text(&words::SAY_THE_FIRST_THING));
}

#[test]
fn a_pane_too_short_for_the_scene_keeps_its_words_over_the_message_box() {
    for touch in [false, true] {
        let (cx, _) = silent(touch, Access::OPEN);
        let laid = view::testing::laid::laid_within(cx.root(), cx.styles(), (390., 200.));
        let pane = laid.place("unspoken").expect("the scene's pane");
        let said = laid.said();
        for words in [words::NO_MESSAGES, words::SAY_THE_FIRST_THING] {
            let line = said.iter().find(|line| line.says == words.said());
            let drawn = line.expect("the scene's words").drawn;
            assert!(drawn.top >= pane.top, "{drawn:?} {pane:?}");
            assert!(drawn.bottom <= pane.bottom, "{drawn:?} {pane:?}");
        }
    }
}

#[test]
fn a_silent_conversation_in_anothers_page_shows_no_scene() {
    let (mut cx, _) = silent(false, Access::OPEN);
    super::frame::framed_whole(&mut cx);
    assert!(cx.find(SCENE).is_none(), "{:?}", cx.texts());
}

fn opening(talk: &Talk, touch: bool, inline: bool) -> TestAppContext {
    let given = Given {
        rows: Some(1),
        latest: true,
        said_alone: true,
        inline,
        ..Given::default()
    };
    let layout = match inline {
        true => FrameLayout::Fit,
        false => FrameLayout::Fill,
    };
    let frame = Framing {
        given: encode(&given),
        hears: true,
        layout,
    };
    let (mut cx, _) = super::card::unfolding_as(frame, talk, None, touch, |cx| {
        cx.host().never::<FrameAsk>();
    });
    cx.run_until_parked();
    cx
}

fn answer(cx: &mut TestAppContext, after: Option<u8>, page: Option<Rows>) {
    cx.host().handle::<FrameAsk>(move |asking| {
        assert_eq!(asking.kind, ROWS);
        let ask: RowsAsk = borsh::from_slice(&asking.body).expect("a rows ask");
        assert_eq!(ask.after, after.map(|cursor| vec![cursor]));
        Ok(page.as_ref().map(encode).unwrap_or_default())
    });
    cx.host().answer_held::<FrameAsk>();
    cx.host().never::<FrameAsk>();
    cx.run_until_parked();
}

fn more(next: u8) -> Rows {
    Rows {
        next: Some(vec![next]),
        reached: Some(u64::from(next)),
        time: Some(u64::from(next)),
        ..Rows::default()
    }
}

#[test]
fn an_empty_page_is_not_the_end_of_a_conversation_among_notices() {
    let talk = super::said_alone::holding((1..=37).map(super::said_alone::notice).collect());
    let request = Row {
        key: "asked".into(),
        actors: vec![7],
        pieces: vec![Piece::Said("Please check the invoice".into())],
        ..Row::default()
    };
    let last = Rows {
        items: vec![request],
        ..Rows::default()
    };
    for (touch, inline) in [(false, false), (true, false), (false, true), (true, true)] {
        for end in [Some(last.clone()), Some(Rows::default()), None] {
            let mut cx = opening(&talk, touch, inline);
            let mut after = None;
            for next in [26, 12] {
                answer(&mut cx, after, Some(more(next)));
                assert!(!cx.has_text(&words::NO_MESSAGES), "{:?}", cx.texts());
                assert!(cx.find("chat-messages-loading").is_some());
                assert_eq!(cx.has_text(&words::LOADING_MESSAGES), !inline);
                after = Some(next);
            }
            let asked = end.as_ref().is_some_and(|page| !page.items.is_empty());
            answer(&mut cx, after, end);
            assert!(cx.find("chat-messages-loading").is_none());
            assert!(!cx.has_text(&words::LOADING_MESSAGES));
            assert_eq!(cx.has_text("Please check the invoice"), asked);
            assert_eq!(cx.has_text(&words::NO_MESSAGES), !asked);
        }
    }
}

#[test]
fn a_written_message_needs_only_the_first_page() {
    let talk = super::said_alone::holding(vec![row(1, 7, "Here it is")]);
    for touch in [false, true] {
        let mut cx = opening(&talk, touch, false);
        assert!(!cx.has_text("Here it is"));
        answer(&mut cx, None, Some(more(26)));
        assert!(cx.has_text("Here it is"));
        answer(&mut cx, Some(26), None);
        assert!(cx.has_text("Here it is"));
    }
}
