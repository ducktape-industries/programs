//! A conversation over a screen that is not its own, on a ground its embedder draws
//! (`Given::floats_on`): it draws none itself, its words fade out in that at the top, and its field stands
//! level with what the embedder draws beside it.
use super::full_width::{IN_THE_ROOM, at_a_desk, at_work, drawn, framed, page_wide};
use super::linked::{Works, says};
use super::titles::hints;
use super::*;
use conversations::frame::{Given, Ground};
use view::methods::{FrameLayout, LinkPlace};
use view::testing::laid::{Place, laid};
use view::wire::gpui::AlignItems;

const FIELDS_ROW: &str = "chat-field-row";
const GROUNDLESS: [&str; 5] = [
    "chat-root",
    "chat-room",
    "chat-room-place",
    "chat-room-compose",
    FIELDS_ROW,
];
pub(super) const STANDS: Ground = Ground {
    is_field_first: false,
    field: 55,
    left: 0,
    right: 60,
    between: 0,
};
/// As an earlier embedder gave it, whose ground hung down from the field.
const HANGS: Ground = Ground {
    is_field_first: true,
    field: 55,
    left: 60,
    right: 0,
    between: 36,
};

pub(super) fn over_a_screen(ground: Ground) -> Given {
    Given {
        floats_on: Some(ground),
        writes_to: Some("ada".into()),
        ..Given::default()
    }
}

fn on_its_own(touch: bool, talk: Talk, works: &Works) -> (TestAppContext, Entity<Conversation>) {
    match touch {
        true => drawn(false, page_wide(), talk, |cx| works.serve(cx)),
        false => at_a_desk(false, talk, |cx| works.serve(cx)),
    }
}

fn floating(touch: bool, ground: Ground, works: &Works) -> TestAppContext {
    let (mut cx, _view) = on_its_own(touch, Talk::new(), works);
    framed(&mut cx, &over_a_screen(ground));
    cx
}

fn ground(cx: &TestAppContext, key: &str) -> Option<view::Hsla> {
    let fill = cx.style(key).background.as_ref()?;
    fill.color()?.as_solid()
}

fn has(cx: &TestAppContext, message: &str, part: &str) -> bool {
    cx.find(&format!("chat-message-{message}-{part}")).is_some()
}

fn places(cx: &TestAppContext, touch: bool, keys: [&str; 2]) -> [Place; 2] {
    let room = match touch {
        true => "chat-room-place",
        false => "chat-room",
    };
    let laid = laid(cx.node(room), cx.styles(), 436.);
    keys.map(|key| {
        let place = laid.place(key);
        place.unwrap_or_else(|| panic!("{key} is not drawn, touch {touch}"))
    })
}

#[test]
fn the_readers_own_words_stand_in_a_box_and_all_else_bare_on_the_embedders_ground() {
    for touch in [true, false] {
        for stands in [STANDS, HANGS] {
            let cx = floating(touch, stands, &Works::default());
            let own = ["m1", "m2", "m3"].map(|message| has(&cx, message, "own"));
            assert_eq!(own, [true, false, true], "{touch}");
            assert!(ground(&cx, "chat-message-m1-own").is_some(), "{touch}");
            for message in ["m1", "m2", "m3"] {
                for beside in ["avatar", "author", "time", "parting", "actions"] {
                    assert!(!has(&cx, message, beside), "{touch} {message} {beside}");
                }
            }
            for key in GROUNDLESS {
                let is_drawn = cx.find(key).is_some();
                assert!(!is_drawn || ground(&cx, key).is_none(), "{touch} {key}");
            }
        }
    }
}

#[test]
fn the_field_asks_whom_it_is_written_to() {
    for touch in [true, false] {
        let cx = floating(touch, STANDS, &Works::default());
        assert_eq!(hints(cx.root()), ["Ask ada…"], "{touch}");
    }
}

#[test]
fn the_fields_row_is_as_tall_as_told_and_clear_of_what_the_embedder_draws_beside_it() {
    for touch in [true, false] {
        for stands in [STANDS, HANGS] {
            let cx = floating(touch, stands, &Works::default());
            let field = format!("draft-{}/box", Address::of(a_page()).place_key());
            let [row, field] = places(&cx, touch, [FIELDS_ROW, &field]);
            assert_eq!(row.height(), f32::from(stands.field), "{touch}");
            assert!(field.left >= f32::from(stands.left), "{touch}");
            assert!(field.right <= 436. - f32::from(stands.right), "{touch}");
        }
    }
}

#[test]
fn the_words_stand_over_the_field_on_any_ground() {
    for touch in [true, false] {
        for stands in [STANDS, HANGS] {
            let cx = floating(touch, stands, &at_work());
            let [row, words] = places(&cx, touch, [FIELDS_ROW, IN_THE_ROOM]);
            assert!(words.bottom <= row.top, "{touch}");
        }
    }
}

const FADE: &str = "chat-timeline-fades";

#[test]
fn the_words_fade_out_at_its_top_and_the_oldest_rests_clear_of_that() {
    for touch in [true, false] {
        let works = Works::default();
        let (whole, _view) = on_its_own(touch, Talk::new(), &works);
        assert!(whole.find(FADE).is_none(), "{touch}");
        let cx = floating(touch, STANDS, &works);
        let [fade, oldest] = places(&cx, touch, [FADE, "chat-message-m1-own"]);
        assert_eq!((fade.top, fade.bottom), (0., 16.), "{touch}");
        assert_eq!(oldest.top, fade.bottom, "{touch}");
    }
}

#[test]
fn the_oldest_gets_its_room_once_nothing_older_can_come_in_over_it() {
    for touch in [true, false] {
        for (roots, rows_over_it) in [(3, 1), (400, 0)] {
            let talk = super::older::talk_of(roots, 0);
            let (mut cx, view) = on_its_own(touch, talk, &Works::default());
            framed(&mut cx, &over_a_screen(STANDS));
            let lead = view.read(|chat| {
                let listing = chat.listing(Pane::Timeline);
                listing.map(|listing| listing.lead())
            });
            assert_eq!(lead, Some(rows_over_it), "{touch}, {roots}");
        }
    }
}

/// More is said here than its frame has room for, so the words give way to the field under them.
#[test]
fn a_menu_that_opens_over_it_leaves_its_words_and_its_field_where_they_stood() {
    for touch in [true, false] {
        let mut cx = floating(touch, STANDS, &at_work());
        cx.host().stream::<FramingGiven>().send(Framing {
            given: conversations::frame::encode(&over_a_screen(STANDS)),
            layout: FrameLayout::Fit,
            ..Framing::default()
        });
        cx.simulate_resize(436., 780.);
        cx.run_until_parked();
        let stand = |cx: &TestAppContext| {
            let laid = laid(cx.root(), cx.styles(), 436.);
            [IN_THE_ROOM, FIELDS_ROW].map(|key| laid.place(key).expect("it is drawn"))
        };
        let [_, field] = stand(&cx);
        let room = field.bottom - 8.;
        cx.simulate_resize(436., room);
        cx.run_until_parked();
        let before = stand(&cx);
        assert!(before[1].bottom <= room, "{touch} {before:?}");
        let (row, over) = ("chat-message-m2-row", ["lifted", "menu"]);
        let over = format!("chat-{}-overlay-modal", over[usize::from(!touch)]);
        match touch {
            true => cx.simulate_aux_click(row),
            false => super::again::opens_the_menu(&mut cx, row, touch),
        }
        cx.run_until_parked();
        assert!(cx.find(&over).is_some(), "{touch}");
        assert_eq!(stand(&cx), before, "{touch}");
    }
}

#[test]
fn no_line_of_the_debug_setting_stands_over_its_words() {
    for touch in [true, false] {
        let mut cx = floating(touch, STANDS, &Works::default());
        super::debug::debug(&mut cx, true);
        let lines = ["m1", "m2", "m3"].map(|message| has(&cx, message, "debug"));
        assert_eq!(lines, [false; 3], "{touch}");
    }
}

#[test]
fn the_microphone_gives_its_place_to_send_once_something_is_written() {
    let mut cx = floating(false, STANDS, &Works::default());
    let draft = format!("draft-{}", Address::of(a_page()).place_key());
    let stand = |cx: &TestAppContext| {
        ["voice", "send"].map(|part| cx.find(&format!("{draft}/{part}")).is_some())
    };
    assert_eq!(stand(&cx), [true, false]);
    cx.simulate_input(&format!("{draft}/editor"), "is it up?");
    cx.run_until_parked();
    assert_eq!(stand(&cx), [false, true]);
}

#[test]
fn what_is_looked_for_in_it_is_typed_at_the_head_of_the_words() {
    let mut cx = floating(false, STANDS, &at_work());
    let editor = format!("draft-{}/editor", Address::of(a_page()).place_key());
    cx.simulate_focus(&editor);
    cx.simulate_key_down(&editor, "ctrl-f");
    cx.run_until_parked();
    let [find, words] = places(&cx, false, [crate::find::FIELD, IN_THE_ROOM]);
    assert!(find.bottom <= words.top);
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
    framed(&mut cx, &over_a_screen(STANDS));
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
    assert!(has(&cx, "m1", "own"));
}

#[test]
fn an_answer_under_way_says_what_is_done_and_a_press_opens_that_work() {
    for touch in [true, false] {
        let works = at_work();
        let mut cx = floating(touch, STANDS, &works);
        assert_eq!(
            cx.style(IN_THE_ROOM).align_items,
            Some(AlignItems::FlexStart)
        );
        assert_eq!(says(&cx, IN_THE_ROOM), ["searching code"], "{touch}");
        let running = working_view::mark_key(&works.marks.borrow()[0].work());
        cx.simulate_click(&format!("chat-working-{running}"));
        cx.run_until_parked();
        let opened = cx.host().visited(LinkPlace::Beside);
        assert!(opened[0].ends_with("/8/~52"), "{touch} {opened:?}");
    }
}
