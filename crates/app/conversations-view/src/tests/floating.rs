//! A conversation over a screen that is not its own, on a ground its embedder draws
//! (`Given::floats_on`): it draws none itself, and its field stands level with what the embedder draws
//! beside it.
use super::full_width::{IN_THE_ROOM, at_a_desk, at_work, drawn, framed, page_wide};
use super::linked::{Works, says};
use super::titles::hints;
use super::*;
use conversations::frame::{FIELD, FieldStands, Given, Ground};
use view::methods::LinkPlace;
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
const STANDS: Ground = Ground {
    is_field_first: false,
    field: 55,
    left: 0,
    right: 60,
    between: 0,
};
const HANGS: Ground = Ground {
    is_field_first: true,
    field: 55,
    left: 60,
    right: 0,
    between: 36,
};

fn over_a_screen(ground: Ground) -> Given {
    Given {
        floats_on: Some(ground),
        writes_to: Some("ada".into()),
        ..Given::default()
    }
}

fn floating(touch: bool, ground: Ground, works: &Works) -> TestAppContext {
    let (mut cx, _view) = match touch {
        true => drawn(false, page_wide(), Talk::new(), |cx| works.serve(cx)),
        false => at_a_desk(false, Talk::new(), |cx| works.serve(cx)),
    };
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
fn the_words_stand_over_the_field_or_under_it_past_what_the_embedder_draws_between() {
    for touch in [true, false] {
        let works = at_work();
        let cx = floating(touch, STANDS, &works);
        let [row, words] = places(&cx, touch, [FIELDS_ROW, IN_THE_ROOM]);
        assert!(words.bottom <= row.top, "{touch}");
        let cx = floating(touch, HANGS, &works);
        let [row, words] = places(&cx, touch, [FIELDS_ROW, IN_THE_ROOM]);
        assert!(row.top == 0. && words.top >= row.bottom + 36., "{touch}");
    }
}

#[test]
fn what_is_looked_for_in_it_is_typed_at_the_head_of_the_words() {
    for stands in [STANDS, HANGS] {
        let mut cx = floating(false, stands, &at_work());
        let editor = format!("draft-{}/editor", Address::of(a_page()).place_key());
        cx.simulate_focus(&editor);
        cx.simulate_key_down(&editor, "ctrl-f");
        cx.run_until_parked();
        let [row, find] = places(&cx, false, [FIELDS_ROW, crate::find::FIELD]);
        let [words, _] = places(&cx, false, [IN_THE_ROOM, FIELDS_ROW]);
        assert!(find.bottom <= words.top);
        assert!(!stands.is_field_first || find.top >= row.bottom + 36.);
    }
}

#[test]
fn its_embedder_is_told_how_tall_the_field_stands_where_it_draws_beyond_it() {
    for touch in [true, false] {
        let mut cx = floating(touch, STANDS, &Works::default());
        assert!(cx.find("chat-room-field").is_none(), "{touch}");
        let told = super::frame::told(&mut cx);
        framed(&mut cx, &over_a_screen(HANGS));
        for (top, tall) in [(0., 55.), (8., 55.), (0., 75.)] {
            cx.simulate_bounds("chat-room-field", (0., top), (380., tall));
        }
        let told = told.borrow();
        let told = told.iter().filter(|asking| asking.kind == FIELD);
        let told = told.map(|asking| conversations::frame::decode(&asking.body));
        let told: Vec<Option<FieldStands>> = told.collect();
        let stood = [55, 75].map(|height| Some(FieldStands { height }));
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
        let running = working_view::mark_key(&works.marks.borrow()[0]);
        cx.simulate_click(&format!("chat-working-{running}"));
        cx.run_until_parked();
        let opened = cx.host().visited(LinkPlace::Beside);
        assert!(opened[0].ends_with("/8/~52"), "{touch} {opened:?}");
    }
}
