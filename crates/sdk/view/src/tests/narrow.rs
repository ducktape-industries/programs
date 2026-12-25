//! A pane narrower than the smallest phone, as large letters make it: what a row cuts to one line goes
//! on there, its parts go under each other, and with room nothing is drawn otherwise.
use gpui::{FlexWrap, WhiteSpace};

use super::*;
use crate::design::{self, one_line, rem, tall, wraps};

const PHONE: f32 = 320.;
const TALL: f32 = 600.;

#[derive(Default, Serialize, Deserialize)]
struct Rooms;

impl View for Rooms {
    const NAME: &'static str = "Rooms";
}

impl Render for Rooms {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (*cx.global::<Theme>(), window.ladder());
        let title = one_line(div().id("title"), &ladder).child("Release planning for the spring");
        let badge = tall(div().id("badge"), rem(20.), &ladder).child("12 unread");
        let row = design::beside(div().id("words")).child(title);
        wraps(div().id("row").flex(), &ladder)
            .child(row)
            .child(badge)
            .child(design::row(("kit", 0usize), &ladder, &theme).child("a row of the kit"))
    }
}

fn is_whole(cx: &TestAppContext) -> bool {
    let (row, title, badge) = (cx.style("row"), cx.style("title"), cx.style("badge"));
    let whole = title.text.white_space != Some(WhiteSpace::Nowrap);
    assert_eq!(row.flex_wrap == Some(FlexWrap::Wrap), whole);
    assert_eq!(badge.size.height.is_none(), whole);
    assert_eq!(badge.min_size.height.is_some(), whole);
    let is_cut = |words: &str| cx.cut().iter().any(|cut| cut == words);
    assert_eq!(is_cut("Release planning for the spring"), !whole);
    assert!(!is_cut("12 unread"));
    whole
}

#[test]
fn a_row_goes_on_to_the_next_line_in_a_pane_narrower_than_a_phone() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        cx.simulate_resize(PHONE, TALL);
        cx.open::<Rooms>();
        assert!(!is_whole(&cx));

        cx.simulate_resize(PHONE - 1., TALL);
        assert!(is_whole(&cx));

        cx.simulate_resize(PHONE, TALL);
        assert!(!is_whole(&cx));
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Opened;

impl View for Opened {
    const NAME: &'static str = "Opened";
}

impl Render for Opened {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (*cx.global::<Theme>(), window.ladder());
        let menu = design::menu("menu", "Actions", gpui::point(px(0.), px(0.)), &theme);
        let act =
            |n: usize| design::menu_item(("act", n), "Copy link", &ladder, &theme, |_, _, _| {});
        div().child((0..8).fold(menu, |menu, n| menu.item(act(n))))
    }
}

#[test]
fn a_menu_taller_than_a_phones_screen_scrolls() {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    cx.simulate_resize(PHONE, TALL);
    cx.open::<Opened>();
    assert!(
        cx.find("rows").is_none(),
        "eight rows of 44 have room in 600"
    );
    for (width, height) in [(PHONE, 300.), (125., 271.)] {
        cx.simulate_resize(width, height);
        assert_eq!(cx.style("rows").overflow.y, Some(gpui::Overflow::Scroll));
        let tall = crate::testing::drawn_px(cx.style("rows").max_size.height);
        assert!(tall.is_some_and(|tall| tall < height));
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Keeps;

impl View for Keeps {
    const NAME: &'static str = "Keeps";
}

impl Render for Keeps {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = window.ladder();
        div().child(cx.memo("kept", (), move |_, _, _| {
            one_line(div().id("title"), &ladder).child("Release planning for the spring")
        }))
    }
}

#[test]
fn what_a_view_keeps_is_drawn_again_as_its_pane_turns_narrow() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(PHONE, TALL);
    cx.open::<Keeps>();
    let cut = |cx: &TestAppContext| cx.style("title").text.white_space;
    assert_eq!(cut(&cx), Some(WhiteSpace::Nowrap));
    cx.simulate_resize(PHONE - 1., TALL);
    assert_eq!(cut(&cx), Some(WhiteSpace::Normal));
    cx.simulate_resize(PHONE, TALL);
    assert_eq!(cut(&cx), Some(WhiteSpace::Nowrap));
}

#[derive(Default, Serialize, Deserialize)]
struct Sidebar;

impl View for Sidebar {
    const NAME: &'static str = "Sidebar";
    const MIN_WINDOW_WIDTH: crate::Rems = rem(200.);
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(if window.ladder().narrow {
            "narrow"
        } else {
            "wide"
        })
    }
}

#[test]
fn a_view_made_for_less_than_a_phone_has_room_down_to_its_own_least_width_under_a_pointer() {
    for (touch, pane, said) in [
        (false, 236., "wide"),
        (false, 200., "wide"),
        (false, 199., "narrow"),
        (true, 236., "narrow"),
    ] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        cx.simulate_resize(pane, TALL);
        cx.open::<Sidebar>();
        assert!(cx.has_text(said), "{touch} {pane}");
    }
}

#[test]
fn a_pane_is_drawn_again_only_as_it_turns_narrow_or_wide() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(PHONE + 200., TALL);
    cx.open::<Rooms>();
    let drawn = cx.renders();
    cx.simulate_resize(PHONE + 100., TALL);
    assert_eq!(cx.renders(), drawn);
    cx.simulate_resize(PHONE - 100., TALL);
    assert_eq!(cx.renders(), drawn + 1);
    cx.simulate_resize(PHONE - 150., TALL);
    assert_eq!(cx.renders(), drawn + 1);
}

#[test]
fn a_rows_words_shrink_before_what_stands_beside_them() {
    let (node, styles, _) = testing::lower(|_: &mut Context<()>| design::beside(div()));
    let words: &gpui::StyleRefinement = &styles[node.style().unwrap()];
    assert_eq!(words.flex_grow, Some(1.));
    assert_eq!(words.min_size.width, Some(gpui::Length::from(px(0.))));
    assert!(words.flex_shrink > Some(1.));
}

#[derive(Default, Serialize, Deserialize)]
struct Tall;

impl View for Tall {
    const NAME: &'static str = "Tall";
}

impl Render for Tall {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let title = design::beside(div().id("title")).child("Release planning");
        let column = div().id("column").flex().flex_col();
        column.child(title).child("3 things")
    }
}

#[test]
#[should_panic(expected = "stand in a column")]
fn words_that_ask_for_a_width_are_refused_in_a_column() {
    TestAppContext::new().open::<Tall>();
}

const WAITS: &str = "in #general, waiting for the model since 8:53 AM";

#[derive(Default, Serialize, Deserialize)]
struct Agents;

impl View for Agents {
    const NAME: &'static str = "Agents";
}

impl Render for Agents {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (*cx.global::<Theme>(), window.ladder());
        let caption = design::row_caption(WAITS, &ladder, &theme).id("waits");
        let words = design::row_words(design::row_title("chief", &ladder, &theme)).child(caption);
        let row = design::row("agent", &ladder, &theme);
        design::page("agents", "Agents", design::Nav::Child, &ladder, &theme)
            .caption(WAITS)
            .child(row.min_h(ladder.row_tall).child(words))
    }
}

#[test]
fn a_caption_has_two_lines_on_a_phone_and_one_on_a_desk() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        cx.simulate_resize(PHONE, TALL);
        cx.open::<Agents>();
        for caption in ["waits", "agents-caption"] {
            let words = &cx.style(caption).text;
            let is_one_line = words.white_space == Some(WhiteSpace::Nowrap);
            let drawn = (words.line_clamp, is_one_line);
            assert_eq!(
                drawn,
                (touch.then_some(2), !touch),
                "{caption}, touch {touch}"
            );
        }
        let keeps_its_height = cx.style("agent").flex_shrink == Some(0.);
        assert_eq!(keeps_its_height, touch, "a column that scrolls presses it");

        cx.simulate_resize(PHONE - 1., TALL);
        assert_eq!(cx.cut(), Vec::<String>::new(), "touch {touch}");
        assert_eq!(cx.style("agent").flex_shrink, Some(0.));
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Accounts;

impl View for Accounts {
    const NAME: &'static str = "Accounts";
}

impl Render for Accounts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, ladder) = (*cx.global::<Theme>(), window.ladder());
        crate::uniform_list("accounts", 2, move |range, _, _| {
            range
                .map(|n| design::row(n, &ladder, &theme))
                .map(|row| row.child(design::row_caption(WAITS, &ladder, &theme)))
                .collect::<Vec<_>>()
        })
    }
}

#[test]
#[should_panic(expected = "the rows of a uniform_list are all as tall as one")]
fn a_caption_in_a_uniform_list_fails_a_phones_test() {
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    cx.simulate_resize(PHONE, TALL);
    cx.open::<Accounts>();
}
