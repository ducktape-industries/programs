use super::*;
use crate::edit::Target;
use crate::words;
use conversations::frame;
use view::wire::ListCommand;

const BOX: &str = "pages-bubble-5";
const FRAME: &str = "pages-bubble-5-frame";
const CLOSE: &str = "pages-bubble-5-close";

#[test]
fn the_frame_has_the_whole_width_and_its_close_gives_the_block_the_keys_a_pointer_has() {
    for (width, touch) in [(390., true), (2000., false)] {
        for count in [0, 1, 4] {
            let mut cx = discussed_on(width, touch, |view| {
                *view.open_page.talk.parts = Loadable::Ready(vec![heard(6, 2), heard(5, count)]);
                view.show_comments(5);
            });
            assert!(!cx.has_text(&words::COMMENTS));
            let label = cx.interactivity(BOX).aria.label.as_deref();
            assert_eq!(label, Some(words::COMMENTS.said()));
            assert_eq!(
                cx.node(BOX).children(),
                std::slice::from_ref(cx.node(FRAME))
            );
            assert!(fits(&cx, FRAME));
            assert_eq!(framed(&mut cx, FRAME), conversation(5));
            cx.simulate_frame_ask(FRAME, None, frame::SHOWN, Vec::new());
            cx.run_until_parked();
            assert!(cx.find(BOX).is_some());
            cx.simulate_frame_ask(FRAME, None, frame::CLOSE, Vec::new());
            cx.run_until_parked();
            assert!(cx.find(BOX).is_none());
            let field = crate::hand::field_id(5);
            let keys = (!touch).then_some(field.as_str());
            assert_eq!(cx.focused().and_then(Node::key), keys);
        }
    }
}

#[test]
fn the_first_comment_keeps_the_frame_in_place_and_toggle_and_escape_still_close() {
    let (mut cx, pages) = opened_on_two_blocks();
    cx.update(&pages, |view, _, cx| {
        view.chain = CHAIN.into();
        view.open_comments(5, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.node(BOX).children()[0].key(), Some(FRAME));
    cx.update(&pages, |view, _, cx| {
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(cx.node(BOX).children()[0].key(), Some(FRAME));
    assert_eq!(framed(&mut cx, FRAME), conversation(5));
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_none());
    cx.simulate_click("pages-row-5-comments");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_some());
    cx.simulate_field_key(&crate::hand::field_id(5), "escape");
    cx.run_until_parked();
    assert!(cx.find(BOX).is_none());
}

#[test]
fn a_box_closed_leaves_nothing_chosen_in_the_words_it_brings_the_keys_to() {
    let (mut cx, pages) = paged(2000., false, |view| {
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 2)]);
    });
    let words = crate::hand::field_id(5);
    let long = cx.field_text(&words).expect("block 5 is drawn").len();
    cx.simulate_focus(&words);
    cx.simulate_select(&words, 0..long);
    cx.run_until_parked();
    cx.simulate_press("pages-row-5-comments");
    cx.run_until_parked();
    cx.simulate_frame_ask(FRAME, None, frame::CLOSE, Vec::new());
    cx.run_until_parked();
    assert_eq!(cx.focused().and_then(Node::key), Some(words.as_str()));
    let chosen = pages.read(|view| {
        let row = view.doc.as_ref().and_then(|doc| doc.row(5));
        row.expect("block 5").selection()
    });
    assert_eq!(chosen, long..long, "a letter typed takes no word away");
}

#[test]
fn a_box_that_cannot_report_a_press_still_closes() {
    for hears in [false, true] {
        let (mut cx, pages) = opened_on_two_blocks();
        cx.update(&pages, |view, _, cx| {
            view.chain = CHAIN.into();
            view.host_frames_hear = hears;
            *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
            view.show_comments(5);
            cx.notify();
        });
        cx.run_until_parked();
        if hears {
            assert!(cx.find(CLOSE).is_none());
            cx.simulate_frame_stopped(FRAME, "no view");
            cx.run_until_parked();
        }
        cx.simulate_click(CLOSE);
        cx.run_until_parked();
        assert!(cx.find(BOX).is_none());
        cx.simulate_click("pages-row-5-comments");
        cx.run_until_parked();
        assert_eq!(cx.find(CLOSE).is_none(), hears);
    }
}

fn asks_for_the_keyboard(cx: &TestAppContext) -> bool {
    let Node::Embed { given, .. } = cx.node(FRAME) else {
        panic!("the box frames its conversation");
    };
    frame::decode::<frame::Given>(given)
        .expect("the frame is handed a given")
        .compose
}

#[test]
fn a_box_the_reader_opens_at_its_block_asks_for_the_keyboard_and_one_a_link_opens_does_not() {
    let (mut cx, pages) = opened_on_two_blocks();
    cx.update(&pages, |view, _, cx| {
        view.chain = CHAIN.into();
        view.open_comments(5, cx);
    });
    cx.run_until_parked();
    assert!(asks_for_the_keyboard(&cx));
    cx.update(&pages, |view, _, cx| {
        view.close_comments(cx);
        view.show_comments(5);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(!asks_for_the_keyboard(&cx));
}

fn stands_at(pages: &Entity<Pages>) -> (usize, f32) {
    pages.read(|view| {
        let drawn = view.open_page.listed.drawn().expect("the page's list");
        let top = drawn.state.logical_scroll_top();
        (top.item_ix, f32::from(top.offset_in_item))
    })
}

#[test]
fn a_box_opened_at_the_papers_foot_is_brought_into_sight_and_kept_there_as_it_grows() {
    let (mut cx, pages) = paged(390., true, |view| {
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
    });
    cx.simulate_range("pages-rows", 0..4);
    let (paper, line_and_box) = ("pages-paper-sight-1-1", "pages-row-5-sight-1-1");
    assert!(cx.find(paper).is_none(), "nothing is asked before it opens");
    cx.simulate_press("pages-row-5-comments");
    cx.simulate_bounds(paper, (0., 100.), (390., 600.));
    cx.simulate_bounds(line_and_box, (0., 650.), (390., 250.));
    assert_eq!(stands_at(&pages), (0, 200.), "by what the paper hid of it");
    cx.simulate_bounds(line_and_box, (0., 450.), (390., 250.));
    cx.simulate_bounds(line_and_box, (0., 450.), (390., 400.));
    assert_eq!(stands_at(&pages), (0, 350.));
    cx.simulate_bounds(line_and_box, (0., 300.), (390., 400.));
    cx.simulate_bounds(line_and_box, (0., 600.), (390., 400.));
    cx.simulate_bounds(line_and_box, (0., 600.), (390., 440.));
    assert_eq!(stands_at(&pages), (0, 350.), "the reader scrolled it away");
    cx.simulate_press("pages-row-5-comments");
    assert!(cx.find(paper).is_none() & cx.find(line_and_box).is_none());
}

fn asked_of_the_list(cx: &mut TestAppContext) -> Vec<ListCommand> {
    let mut asked = Vec::new();
    loop {
        let report = cx.tick(Vec::new());
        let Node::List { commands, .. } = cx.node("pages-rows") else {
            panic!("a page is a list of its lines");
        };
        asked.extend(commands.iter().cloned());
        if !report.busy && report.requests == 0 {
            return asked;
        }
    }
}

#[test]
fn a_box_opened_from_the_bar_at_a_block_out_of_sight_turns_the_page_to_that_block() {
    for (seen, turns) in [(0..4, false), (3..4, true)] {
        let (mut cx, pages) = paged(390., true, |view| {
            view.open_page.focus = Focus::on(Some(5));
            *view.open_page.talk.parts = Loadable::Ready(Vec::new());
        });
        cx.simulate_range("pages-rows", seen);
        cx.update(&pages, |view, _, cx| view.start_comment(cx));
        let asked = asked_of_the_list(&mut cx);
        assert_eq!(
            asked.contains(&ListCommand::ScrollToRevealItem(1)),
            turns,
            "{asked:?}"
        );
        assert_eq!(framed(&mut cx, "pages-bubble-5-frame"), conversation(5));
    }
}

#[test]
fn a_box_the_page_turned_to_is_brought_up_from_where_the_list_says_it_stands() {
    let (mut cx, pages) = paged(390., true, |view| {
        view.open_page.focus = Focus::on(Some(5));
        *view.open_page.talk.parts = Loadable::Ready(Vec::new());
    });
    cx.simulate_range("pages-rows", 3..4);
    cx.simulate_press("pages-bar-comment");
    let told = |cx: &mut TestAppContext, asked: u64| {
        let (paper, line_and_box) = ("pages-paper-sight-1", "pages-row-5-sight-1");
        cx.simulate_bounds(&format!("{paper}-{asked}"), (0., 100.), (390., 600.));
        cx.simulate_bounds(&format!("{line_and_box}-{asked}"), (0., 650.), (390., 250.));
    };
    told(&mut cx, 1);
    assert_eq!(
        stands_at(&pages),
        (3, 0.),
        "the list has yet to say it turned"
    );
    cx.simulate_range("pages-rows", 1..4);
    assert_eq!(stands_at(&pages), (1, 0.));
    told(&mut cx, 2);
    assert_eq!(stands_at(&pages), (1, 200.));
}

fn a_table_commented_on() -> (TestAppContext, Entity<Pages>) {
    paged(390., true, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(6, 1)]);
    })
}

#[test]
fn the_comments_of_a_table_open_under_its_last_line_and_leave_its_rows_together() {
    let (mut cx, _) = a_table_commented_on();
    cx.simulate_range("pages-rows", 0..5);
    cx.simulate_press("pages-row-6-comments");
    let has_the_box = |line: &str| drawn_deferred(cx.node(line), false, "pages-bubble-6").is_some();
    assert!(!has_the_box("pages-row-6-7-whole"));
    assert!(has_the_box("pages-row-6-10-whole"));
}

#[test]
fn the_comments_of_a_table_turn_the_page_to_its_last_line_where_that_is_out_of_sight() {
    for (seen, turns) in [(0..5, false), (0..3, true)] {
        let (mut cx, pages) = a_table_commented_on();
        cx.simulate_range("pages-rows", seen);
        cx.update(&pages, |view, _, cx| view.open_comments(6, cx));
        let asked = asked_of_the_list(&mut cx);
        let last = ListCommand::ScrollToRevealItem(3);
        assert_eq!(asked.contains(&last), turns, "{asked:?}");
    }
}

#[test]
fn a_tables_comments_opened_by_a_link_or_a_new_ones_bubble_turn_to_its_last_line_too() {
    let ways: [fn(&mut Pages, &mut Context<Pages>); 2] = [
        |view, cx| view.arrive(Target::Comments(1, 6), cx),
        |view, _| view.show_comments(6),
    ];
    for opens in ways {
        let (mut cx, pages) = a_table_commented_on();
        cx.simulate_range("pages-rows", 0..3);
        cx.update(&pages, |view, _, cx| {
            opens(view, cx);
            cx.notify();
        });
        let asked = asked_of_the_list(&mut cx);
        let mut turns =
            (asked.iter()).filter(|ask| matches!(ask, ListCommand::ScrollToRevealItem(_)));
        let last = ListCommand::ScrollToRevealItem(3);
        assert_eq!(turns.next_back(), Some(&last), "{asked:?}");
    }
}

#[test]
fn closing_the_comments_of_a_table_leaves_the_page_where_it_is() {
    let (mut cx, pages) = a_table_commented_on();
    cx.simulate_range("pages-rows", 3..5);
    cx.update(&pages, |view, _, cx| view.open_comments(6, cx));
    asked_of_the_list(&mut cx);
    cx.update(&pages, |view, _, cx| view.close_comments(cx));
    let asked = asked_of_the_list(&mut cx);
    let turns = |ask: &ListCommand| matches!(ask, ListCommand::ScrollToRevealItem(_));
    assert!(!asked.iter().any(turns), "{asked:?}");
}
