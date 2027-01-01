//! A phone whose letters stand at their largest, so its screen is a few words wide: what a person does
//! there is laid under what it is done with, and what does not fit is scrolled to.
use super::*;
use view::wire::Node;

const LARGEST: (f32, f32) = (125., 271.);
const USUAL: (f32, f32) = (390., 640.);

fn on_a_phone_of(cx: &mut TestAppContext, (wide, tall): (f32, f32)) {
    cx.simulate_touch(true);
    cx.simulate_resize(wide, tall);
    cx.run_until_parked();
}

fn lifts(cx: &mut TestAppContext, post: &str, (wide, tall): (f32, f32)) {
    on_a_phone_of(cx, (wide, tall));
    cx.simulate_aux_click(&format!("chat-message-{post}-row"));
    cx.run_until_parked();
    cx.simulate_bounds("chat-lifted-row", (0., tall / 2.), (wide, 60.));
    cx.simulate_bounds("chat-lifted-room", (0., 0.), (wide, tall));
    cx.simulate_bounds("chat-lifted-side", (0., 0.), (1., tall));
    cx.run_until_parked();
}

fn wraps(cx: &TestAppContext, key: &str) -> bool {
    cx.style(key).flex_wrap == div().flex_wrap().style().flex_wrap
}

fn scrolls(cx: &TestAppContext, key: &str) -> bool {
    format!("{:?}", cx.style(key).overflow.y) == "Some(Scroll)"
}

#[test]
fn words_take_the_whole_width_of_a_narrow_phone_and_give_it_back() {
    let (mut cx, view, _) = opened();
    let stands = || view.read(|chat| (chat.layout.narrow(), chat.full_width));
    on_a_phone_of(&mut cx, LARGEST);
    assert_eq!(stands(), (true, true));
    on_a_phone_of(&mut cx, USUAL);
    assert_eq!(stands(), (false, false));
    cx.simulate_touch(false);
    cx.simulate_resize(LARGEST.0, LARGEST.1);
    cx.run_until_parked();
    assert_eq!(stands(), (false, false), "a pointer's window keeps its own");
}

#[test]
fn a_composer_on_a_narrow_phone_scrolls_rather_than_leaving_the_screen() {
    let (mut cx, _, _) = opened();
    let composer = format!("draft-{}/composer", place());
    on_a_phone_of(&mut cx, USUAL);
    assert!(!scrolls(&cx, &composer));
    on_a_phone_of(&mut cx, LARGEST);
    assert!(scrolls(&cx, &composer));
    assert!(cx.find("send").is_some());
}

#[test]
fn the_list_keeps_half_a_short_room_when_join_stands_above_it() {
    let (mut cx, _, _) = opened();
    on_a_phone_of(&mut cx, LARGEST);
    super::frame::framed(&mut cx, None, false);
    let room = cx.node("chat-room-place");
    let key = format!("draft-{}/composer", place());
    // At 53 pt, the safe area is 245 tall. The title leaves 163 and Join leaves 106.
    for height in [106., 163.] {
        let drawn = view::testing::laid::laid_within(room, cx.styles(), (LARGEST.0, height));
        let list = drawn.place("chat-timeline").unwrap();
        let field = drawn.place(&key).unwrap();
        assert!(list.height() >= (height / 2.).floor(), "{list:?}");
        assert_eq!(list.bottom, field.top);
        assert!(field.height() > 0. && field.bottom <= height, "{field:?}");
    }
    assert!(scrolls(&cx, &key));
    assert!(!scrolls(&cx, &format!("draft-{}/band", place())));
}

#[test]
fn what_is_done_with_a_message_wraps_into_a_narrow_phone_and_is_scrolled_to() {
    for (screen, is_narrow) in [(USUAL, false), (LARGEST, true)] {
        let (mut cx, _, _) = opened();
        lifts(&mut cx, "m3", screen);
        for row in ["chat-actions-quick", "chat-actions-cells"] {
            assert_eq!(wraps(&cx, row), is_narrow, "{row} at {screen:?}");
        }
        assert_eq!(scrolls(&cx, "chat-lifted-card"), is_narrow);
        let puts_it_back = |part: &str| cx.interactivity(part).on_scroll_wheel.is_some();
        for part in ["chat-actions-quick", "chat-actions-cells"] {
            assert_eq!(puts_it_back(part), !is_narrow, "over {part} at {screen:?}");
        }
        for part in ["chat-lifted-cover", "chat-lifted-veil"] {
            assert!(puts_it_back(part), "over {part} at {screen:?}");
        }
        cx.simulate_click("chat-actions-more");
        cx.run_until_parked();
        assert!(cx.find("chat-actions-delete").is_some());
        assert_eq!(
            scrolls(&cx, "chat-lifted-rest"),
            !is_narrow,
            "one of them scrolls"
        );
    }
}

#[test]
fn a_low_phone_scrolls_to_what_more_unfolds() {
    let (mut cx, _, _) = opened();
    lifts(&mut cx, "m3", (390., 320.));
    cx.simulate_click("chat-actions-more");
    cx.run_until_parked();
    assert!(scrolls(&cx, "chat-lifted-card"));
    assert!(!scrolls(&cx, "chat-lifted-rest"), "one of them scrolls");
}

#[test]
fn a_reaction_the_reader_gave_is_said_to_be_given() {
    let talk = Talk::new();
    let given = "👍".to_owned();
    talk.rows.borrow_mut()[2].reactions = vec![conversations::Reaction {
        emoji: given.clone(),
        count: 1,
        reacted_by_me: true,
    }];
    let (mut cx, _, _) = open_on(talk, |_| {});
    lifts(&mut cx, "m3", USUAL);
    let cell = format!("chat-actions-react-{given}");
    let toggled = cx.interactivity(&cell).aria.toggled;
    assert_eq!(toggled, Some(view::Toggled::True));
}

fn a_row_that_wraps_holds(cx: &TestAppContext, node: &Node, key: &str) -> bool {
    let mut held = node.children().iter();
    let Some(within) = held.find(|child| super::menus::holds(child, key)) else {
        return false;
    };
    let wraps = node
        .style()
        .is_some_and(|row| cx.styles()[row].flex_wrap.is_some());
    wraps || a_row_that_wraps_holds(cx, within, key)
}

#[test]
fn a_pointers_composer_puts_its_controls_under_the_words_in_a_narrow_pane() {
    let (mut cx, _, _) = opened();
    let send = format!("draft-{}/send", place());
    assert!(cx.find(&send).is_some());
    assert!(!a_row_that_wraps_holds(&cx, cx.root(), &send));
    cx.simulate_resize(LARGEST.0, LARGEST.1);
    cx.run_until_parked();
    assert!(a_row_that_wraps_holds(&cx, cx.root(), &send));
}
