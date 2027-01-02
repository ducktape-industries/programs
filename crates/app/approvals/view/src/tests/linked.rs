//! A request opened from its link: beside the lists where both fit, on a page that names them where
//! they do not, and the card alone where another view draws it.
use approvals::{Query, Response as Answered};
use view::Given;
use view::methods::{
    AnswerItem, FrameLayout, Framing, FramingGiven, HostBefore, HostNavigate, HostReturn,
    HostRoute, HostShowing, ItemAsk, ItemIs, Navigation, WatchItemAsks,
};
use view::prelude::{Query as Asks, Theme};
use view::testing::TestAppContext;

use super::{
    Book, EDDY, ORTHORY, answered, archive, asked, hosting, one, press, rename, shows, sign_in,
};
use crate::Requests;

const WIDE: f32 = 1000.;
const NARROW: f32 = 480.;

fn book() -> Book {
    let limit = asked(1, "Raise the upload limit", one(rename("uploads", "large")));
    let door = asked(6, "Close the old door", one(rename("door", "shut")));
    let of_eddy = approvals::Request {
        signers: vec![EDDY],
        ..door
    };
    Book::of(vec![
        answered(limit, ORTHORY, 950, Answered::Ran),
        asked(
            3,
            "Archive the old build room",
            one(archive("builds", true)),
        ),
        asked(5, "Archive the old test room", one(archive("tests", true))),
        asked(
            7,
            "Rename the release room",
            one(rename("releases", "ships")),
        ),
        answered(of_eddy, EDDY, 1300, Answered::Ran),
    ])
}

fn drawn_in(framing: Option<Framing>, n: u64, width: f32) -> TestAppContext {
    let mut cx = hosting(&book());
    let says_what_frames_it = cx.host().stream::<FramingGiven>();
    cx.open::<Requests>();
    if let Some(framing) = framing {
        says_what_frames_it.send(framing);
    }
    cx.host().stream::<HostRoute>().send(n.to_string());
    cx.simulate_resize(width, 700.);
    cx.run_until_parked();
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

fn in_a_pane(n: u64, width: f32) -> TestAppContext {
    drawn_in(Some(Framing::default()), n, width)
}

fn reads_a_list(cx: &TestAppContext) -> bool {
    let asked = cx.host().requests::<Asks<approvals::Approvals>>();
    let lists = |query: &Query| matches!(query, Query::WaitingFor { .. } | Query::Answers { .. });
    asked.iter().any(lists)
}

fn is_marked(cx: &TestAppContext, row: &str) -> bool {
    let fill = cx.style(row).background.as_ref();
    let color = fill.and_then(|fill| fill.color());
    color.and_then(|color| color.as_solid()) == Some(Theme::light().accent_soft)
}

fn last_step(cx: &TestAppContext) -> Option<Navigation> {
    cx.host().requests::<HostNavigate>().pop()
}

#[test]
fn in_a_wide_pane_it_stands_beside_the_lists_with_its_row_marked() {
    let cx = in_a_pane(7, WIDE);
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(is_marked(&cx, "approval-row-7"));
    assert!(!is_marked(&cx, "approval-row-3"));
    assert!(!shows(&cx, "approval-page-back"));
    assert!(
        !shows(&cx, "approval-page-list"),
        "the lists are on the screen"
    );
    assert_eq!(cx.back_handler(), None);
}

#[test]
fn one_of_several_alike_marks_the_row_they_share() {
    let cx = in_a_pane(5, WIDE);
    assert!(is_marked(&cx, "approval-row-3"), "{:?}", cx.texts());
    assert!(!is_marked(&cx, "approval-row-7"));
}

#[test]
fn one_the_reader_answered_opens_in_history_with_its_row_marked() {
    let mut cx = in_a_pane(1, WIDE);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(is_marked(&cx, "approval-answered-1-at-950"));
    press(&mut cx, "approval-tab-waiting");
    assert!(shows(&cx, "approval-row-3"), "{:?}", cx.texts());
}

#[test]
fn one_in_neither_list_opens_with_no_row_marked() {
    let cx = in_a_pane(6, WIDE);
    assert!(cx.has_text("Close the old door"), "{:?}", cx.texts());
    for row in ["approval-row-3", "approval-row-7"] {
        assert!(!is_marked(&cx, row), "{row}");
    }
}

#[test]
fn approving_it_in_place_leaves_the_tab_the_reader_is_on() {
    let mut cx = in_a_pane(7, WIDE);
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-row-3"), "Waiting is still the tab");
    assert!(!shows(&cx, "approval-row-7"));
}

#[test]
fn a_tab_the_reader_picks_before_it_is_read_stays_picked() {
    let mut cx = hosting(&book());
    cx.open::<Requests>();
    cx.simulate_resize(WIDE, 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx.host().never::<Asks<approvals::Approvals>>();
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    press(&mut cx, "approval-tab-history");
    let read = book();
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| read.answer(query));
    cx.host().answer_held::<Asks<approvals::Approvals>>();
    cx.run_until_parked();
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-answered-1-at-950"), "{:?}", cx.texts());
}

#[test]
fn where_the_lists_do_not_fit_the_page_names_them_and_back_leaves_for_where_the_link_was() {
    for touch in [false, true] {
        let mut cx = in_a_pane(7, NARROW);
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
        assert!(!shows(&cx, "approval-tabs"));
        assert!(!reads_a_list(&cx), "a list nobody sees is not read");
        press(&mut cx, "approval-page-back");
        assert_eq!(last_step(&cx), Some(Navigation::Back));
        press(&mut cx, "approval-page-list");
        assert!(shows(&cx, "approval-row-3"), "{:?}", cx.texts());
        assert!(!shows(&cx, "approval-verb-0"));
        let lists = match touch {
            true => Navigation::Replace(Vec::new()),
            false => Navigation::Visit(Vec::new()),
        };
        assert_eq!(last_step(&cx), Some(lists), "a finger closes the request");
        cx.host().stream::<HostReturn>().send(b"7".to_vec());
        cx.run_until_parked();
        assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    }
}

#[test]
fn a_request_opened_from_the_lists_has_its_back_to_them_alone() {
    let mut cx = in_a_pane(7, NARROW);
    press(&mut cx, "approval-page-list");
    press(&mut cx, "approval-alike-3");
    assert!(shows(&cx, "approval-page-back"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-page-list"));
}

#[test]
fn with_nothing_before_it_back_shows_the_lists() {
    let mut cx = in_a_pane(7, NARROW);
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    assert!(!shows(&cx, "approval-page-list"));
    press(&mut cx, "approval-page-back");
    assert!(shows(&cx, "approval-row-3"), "{:?}", cx.texts());
}

#[test]
fn drawn_in_another_view_it_is_its_card_alone_and_reads_no_list() {
    let given = Given {
        inline: true,
        ..Given::default()
    };
    let in_a_message = Framing {
        given: given.to_bytes(),
        hears: false,
        layout: FrameLayout::Flow,
    };
    let cx = drawn_in(Some(in_a_message), 7, WIDE);
    assert!(shows(&cx, "approval-verb-0"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-page"));
    assert!(!shows(&cx, "approval-tabs"));
    assert!(!reads_a_list(&cx));
    assert_eq!(cx.back_handler(), None);
    assert!(cx.style("approvals").size.height.is_none());
}

#[test]
fn nothing_is_drawn_until_the_host_says_what_frames_it() {
    let cx = drawn_in(None, 7, WIDE);
    assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
    assert!(cx.style("approvals-unframed").size.height.is_none());
    assert!(!reads_a_list(&cx));
}

#[test]
fn the_app_hears_which_request_is_shown_and_that_none_is_an_item() {
    let mut cx = in_a_pane(7, NARROW);
    let showing = |cx: &TestAppContext| cx.host().requests::<HostShowing>().pop();
    assert_eq!(showing(&cx).as_deref(), Some("7"));
    press(&mut cx, "approval-page-list");
    assert_eq!(showing(&cx).as_deref(), Some(""), "the program's root");
    let route = "7".to_owned();
    let asks = cx.host().stream::<WatchItemAsks>();
    asks.send(ItemAsk { ask: 4, route });
    cx.run_until_parked();
    let no_item = ItemIs {
        ask: 4,
        item: String::new(),
    };
    assert_eq!(cx.host().requests::<AnswerItem>(), [no_item]);
}

#[test]
fn a_link_that_names_no_request_says_so_over_the_lists_until_one_is_opened() {
    for width in [WIDE, NARROW] {
        let mut cx = hosting(&book());
        cx.open::<Requests>();
        cx.simulate_resize(width, 700.);
        sign_in(&cx, ORTHORY);
        cx.run_until_parked();
        cx.simulate_link_to_nothing("nowhere");
        press(&mut cx, "approval-alike-3");
        assert!(!shows(&cx, view::design::OPENS_NOTHING), "{width}");
    }
}
