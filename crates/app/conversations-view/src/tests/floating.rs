//! A conversation over a screen that is not its own (`Given::floats`): each message, the answer under
//! way and the field on a ground of their own, and nothing drawn behind, between or beside them.
use super::full_width::{IN_THE_ROOM, at_a_desk, at_work, drawn, framed, page_wide};
use super::linked::{Works, says};
use super::titles::hints;
use super::*;
use conversations::frame::{FIELD, FieldStands, Given, RoomLeft};
use view::methods::LinkPlace;
use view::testing::drawn_px;
use view::wire::gpui::AlignItems;

const GROUNDLESS: [&str; 3] = ["chat-root", "chat-room", "chat-room-place"];

fn over_a_screen(room: RoomLeft) -> Given {
    Given {
        floats: Some(room),
        writes_to: Some("ada".into()),
        ..Given::default()
    }
}

fn floating(touch: bool, talk: Talk, works: &Works) -> TestAppContext {
    let (mut cx, _view) = match touch {
        true => drawn(false, page_wide(), talk, |cx| works.serve(cx)),
        false => at_a_desk(false, talk, |cx| works.serve(cx)),
    };
    framed(&mut cx, &over_a_screen(RoomLeft::default()));
    cx
}

fn ground(cx: &TestAppContext, key: &str) -> Option<view::Hsla> {
    let fill = cx.style(key).background.as_ref()?;
    fill.color()?.as_solid()
}

fn has(cx: &TestAppContext, message: &str, part: &str) -> bool {
    cx.find(&format!("chat-message-{message}-{part}")).is_some()
}

#[test]
fn each_message_stands_in_a_slab_with_nothing_beside_it_and_the_readers_own_in_the_other_ink() {
    for touch in [true, false] {
        let cx = floating(touch, Talk::new(), &Works::default());
        for message in ["m1", "m2", "m3"] {
            assert!(has(&cx, message, "slab"), "{touch} {message}");
            for beside in ["avatar", "author", "time", "parting", "own", "actions"] {
                assert!(!has(&cx, message, beside), "{touch} {message} {beside}");
            }
        }
        let (own, others) = ("chat-message-m1-slab", "chat-message-m2-slab");
        let (own, others) = (ground(&cx, own), ground(&cx, others));
        assert!(own.is_some() & others.is_some(), "{touch}");
        assert_ne!(own, others, "{touch}");
        for key in GROUNDLESS {
            let stands = cx.find(key).is_some();
            assert!(!stands || ground(&cx, key).is_none(), "{touch} {key}");
        }
    }
}

#[test]
fn the_field_asks_whom_it_is_written_to_and_stands_clear_of_its_frame() {
    for touch in [true, false] {
        let cx = floating(touch, Talk::new(), &Works::default());
        assert_eq!(hints(cx.root()), ["Ask ada…"], "{touch}");
    }
    let cx = floating(false, Talk::new(), &Works::default());
    let around = &cx.style("chat-room-compose").padding;
    let clear = Some(conversations::frame::CLEAR_OF_THE_EDGES);
    assert_eq!(drawn_px(around.left.map(Into::into)), clear);
    assert_eq!(drawn_px(around.bottom.map(Into::into)), clear);
}

#[test]
fn its_embedder_is_told_how_tall_the_field_stands_where_it_draws_over_it() {
    for touch in [true, false] {
        let mut cx = floating(touch, Talk::new(), &Works::default());
        assert!(cx.find("chat-room-field").is_none(), "{touch}");
        let told = super::frame::told(&mut cx);
        let room = RoomLeft {
            over: 54,
            ..RoomLeft::default()
        };
        framed(&mut cx, &over_a_screen(room));
        for (top, tall) in [(300., 42.), (320., 42.), (300., 62.)] {
            cx.simulate_bounds("chat-room-field", (16., top), (380., tall));
        }
        let told = told.borrow();
        let told = told.iter().filter(|asking| asking.kind == FIELD);
        let told = told.map(|asking| conversations::frame::decode(&asking.body));
        let told: Vec<Option<FieldStands>> = told.collect();
        let stood = [42, 62].map(|height| Some(FieldStands { height }));
        assert_eq!(told, stood, "{touch}");
    }
}

#[test]
fn it_draws_nothing_until_its_first_messages_are_read() {
    let talk = Talk::new();
    let is_out = Rc::new(std::cell::Cell::new(true));
    let (held, answering) = (is_out.clone(), talk.clone());
    let (mut cx, _view) = at_a_desk(false, talk, move |cx| {
        cx.host()
            .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
                (!held.get()).then(|| Ok(answering.answer(query)))
            });
    });
    framed(&mut cx, &over_a_screen(RoomLeft::default()));
    assert_eq!(
        hints(cx.root()),
        [""; 0],
        "its embedder shows what it has till then"
    );
    is_out.set(false);
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    assert_eq!(hints(cx.root()), ["Ask ada…"]);
    assert!(has(&cx, "m1", "slab"));
}

#[test]
fn an_answer_under_way_says_what_is_done_and_a_press_opens_that_work() {
    for touch in [true, false] {
        let works = at_work();
        let mut cx = floating(touch, Talk::new(), &works);
        assert_eq!(
            cx.style(IN_THE_ROOM).align_items,
            Some(AlignItems::FlexStart)
        );
        assert_eq!(says(&cx, IN_THE_ROOM), ["searching code"], "{touch}");
        let running = working_view::mark_key(&works.marks.borrow()[0]);
        cx.simulate_click(&format!("chat-working-{running}"));
        cx.run_until_parked();
        let opened = cx.host().visited(LinkPlace::Beside);
        assert!(opened[0].ends_with("/8/~52"), "{touch} {opened:?}");
    }
}
