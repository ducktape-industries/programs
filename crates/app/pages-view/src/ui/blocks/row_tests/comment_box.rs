use super::*;
use crate::discussion::Commenters;
use crate::edit::Target;
use crate::words;
use conversations::frame;
use view::design::{rem, space};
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

fn on_two_cells(width: f32, touch: bool) -> (TestAppContext, Entity<Pages>) {
    paged(width, touch, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
        let commented = Commenters {
            asked: 2,
            by: vec![18],
        };
        view.open_page.talk.commenters = [(8, commented)].into();
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(8, 2), heard(12, 1)]);
    })
}

#[test]
fn the_comments_of_a_cell_are_counted_right_of_its_line_and_open_under_it() {
    let (head, foot) = ("pages-row-6-7", "pages-row-6-10");
    for (width, touch) in [(2000., false), (390., true)] {
        for (cell, line, other) in [(8, head, foot), (12, foot, head)] {
            let (mut cx, _) = on_two_cells(width, touch);
            let mark = format!("pages-row-{cell}-comments");
            let bubble = format!("pages-bubble-{cell}");
            let is_in = |cx: &TestAppContext, line: &str, part: &str, key: &str| {
                holds(cx, &format!("{line}-{part}"), key)
            };
            assert!(is_in(&cx, line, "lane", &mark), "{cell} at {width}");
            assert!(!is_in(&cx, other, "whole", &mark), "{cell} at {width}");
            cx.simulate_press(&mark);
            cx.run_until_parked();
            assert!(is_in(&cx, line, "whole", &bubble), "{cell} at {width}");
            assert!(!is_in(&cx, other, "whole", &bubble), "{cell} at {width}");
            let frame = format!("{bubble}-frame");
            assert_eq!(framed(&mut cx, &frame), conversation(cell));
            cx.simulate_press(&mark);
            cx.run_until_parked();
            assert!(cx.find(&bubble).is_none(), "the count shuts it again");
            cx.simulate_press(&mark);
            cx.run_until_parked();
            cx.simulate_frame_ask(&frame, None, frame::CLOSE, Vec::new());
            cx.run_until_parked();
            assert!(cx.find(&bubble).is_none());
            let field = crate::hand::field_id(cell);
            let has_the_caret = cx.focused().and_then(Node::key) == Some(field.as_str());
            assert_eq!(has_the_caret, !touch, "{cell} at {width}");
        }
    }
}

#[test]
fn a_cells_open_comments_stand_clear_of_the_line_after_theirs() {
    let below = |cell: u64| {
        let (mut cx, _) = on_two_cells(2000., false);
        cx.simulate_press(&format!("pages-row-{cell}-comments"));
        cx.run_until_parked();
        let padding = &cx.style(&format!("pages-bubble-{cell}-place")).padding;
        (padding.top, padding.bottom)
    };
    let (above, clear) = below(8);
    assert!(above.is_some());
    assert_eq!(clear, above, "a line of the table comes after it");
    assert_eq!(below(12), (above, None), "the page's next block clears it");
}

#[test]
fn the_marks_beside_a_block_stand_at_the_middle_of_its_first_line() {
    type OfWords = fn(f32) -> f32;
    let kinds: [(pages::Kind, OfWords); 3] = [
        (pages::Kind::Paragraph, |words| words),
        (pages::Kind::Callout("TIP".into()), |words| {
            words + 2. * space::MD.0
        }),
        (pages::Kind::Divider, |_| rem(1.).0 + 2. * space::SM.0),
    ];
    let in_a_table = |words: f32| words + 2. * space::XS.0;
    let stands_in = |cx: &TestAppContext, line: &str| {
        let lane = cx.style(&format!("{line}-lane"));
        view::testing::drawn_px(lane.min_size.height)
    };
    let tall = |cx: &mut TestAppContext, pages: &Entity<Pages>, line: OfWords| {
        let words = cx.update(pages, |_, window, _| {
            first_line(&Kind::Paragraph, &window.ladder()).0
        });
        view::testing::drawn_px(Some(view::Rems(line(words)).into()))
    };
    for (width, touch) in [(2000., false), (390., true)] {
        for (kind, line) in kinds.clone() {
            let said = format!("{kind:?} at {width}");
            let (mut cx, pages) = with_blocks(vec![(5, kind, "")]);
            cx.simulate_touch(touch);
            cx.simulate_resize(width, 1000.);
            cx.update(&pages, |view, _, cx| {
                *view.open_page.talk.parts = Loadable::Ready(vec![heard(5, 1)]);
                cx.notify();
            });
            cx.run_until_parked();
            let first_line = tall(&mut cx, &pages, line);
            assert_eq!(stands_in(&cx, "pages-row-5"), first_line, "{said}");
        }
        let (mut cx, pages) = on_two_cells(width, touch);
        let first_line = tall(&mut cx, &pages, in_a_table);
        for line in ["pages-row-6-7", "pages-row-6-10"] {
            assert_eq!(stands_in(&cx, line), first_line, "{line} at {width}");
        }
    }
}

#[test]
fn a_cell_commented_on_is_raised_and_names_itself_and_shows_who_commented_where_faces_are() {
    for (width, touch) in [(2000., false), (390., true)] {
        let (cx, _) = on_two_cells(width, touch);
        let is_raised = |cell: u64| {
            let cell = format!("{}-box", crate::hand::field_id(cell));
            cx.style(&cell).background.is_some()
        };
        assert_eq!([8, 9, 11, 12].map(is_raised), [true, false, false, true]);
        let label = cx.interactivity("pages-row-12-comments").aria.label.clone();
        let cell = "What, row 2, the plan for tomorrow";
        let said = words::on(&words::comments(1), cell);
        assert_eq!(label.map(|label| label.to_string()), Some(said));
        let who = holds(&cx, "pages-row-6-7-whole", "pages-row-8-commented-by-18");
        assert_eq!(who, !touch, "{width}");
    }
}

#[test]
fn each_block_of_a_line_has_a_count_of_its_own_and_an_agent_there_comes_after_them() {
    let work = at_work(11, 17);
    let (mut cx, _) = paged(2000., false, |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, table()), 100));
        view.accounts = agent_named();
        view.open_page.working = Loadable::Ready(vec![work.clone()]).into();
        let commented = vec![heard(6, 1), heard(10, 1), heard(11, 3), heard(12, 1)];
        *view.open_page.talk.parts = Loadable::Ready(commented);
    });
    let lane = cx.node("pages-row-6-10-lane").children().iter();
    let beside: Vec<_> = lane.filter_map(Node::key).collect();
    let mark = mark_on(6, &work);
    let [on_the_line, on_one, on_the_other] = [10, 11, 12].map(|id| format!("pages-row-{id}-said"));
    assert_eq!(beside, [&on_the_line, &on_one, &on_the_other, &mark]);
    let does = format!("{mark}-does");
    assert!(cx.find(&does).is_none(), "its words have no room there");
    cx.simulate_press("pages-row-12-comments");
    cx.run_until_parked();
    let is_open = |block: u64| cx.find(&format!("pages-bubble-{block}")).is_some();
    assert_eq!([6, 10, 11, 12].map(is_open), [false, false, false, true]);
}

#[test]
fn escape_in_a_cell_shuts_its_comments_and_leaves_the_caret_there() {
    let (mut cx, _) = on_two_cells(2000., false);
    let field = crate::hand::field_id(8);
    cx.simulate_press("pages-row-8-comments");
    cx.run_until_parked();
    cx.simulate_focus(&field);
    cx.simulate_field_key(&field, "escape");
    cx.run_until_parked();
    assert!(cx.find("pages-bubble-8").is_none());
    assert_eq!(cx.focused().and_then(Node::key), Some(field.as_str()));
}

#[test]
fn a_link_to_the_comments_of_a_cell_opens_them_at_its_line_with_the_caret_in_the_cell() {
    let (mut cx, pages) = on_two_cells(2000., false);
    cx.simulate_range("pages-rows", 3..5);
    cx.update(&pages, |view, _, cx| {
        view.arrive(Target::Comments(1, 8), cx)
    });
    let asked = asked_of_the_list(&mut cx);
    let line = ListCommand::ScrollToRevealItem(2);
    assert!(asked.contains(&line), "{asked:?}");
    assert!(holds(&cx, "pages-row-6-7-whole", "pages-bubble-8"));
    let field = crate::hand::field_id(8);
    assert_eq!(cx.focused().and_then(Node::key), Some(field.as_str()));
    let named = cx.interactivity("pages-reveal-1").aria.label.clone();
    let cell = words::block(&words::cell(0, 0, "When"), "When");
    assert_eq!(named.map(|named| named.to_string()), Some(cell));
}

#[test]
fn the_comments_in_a_closed_toggle_and_who_wrote_them_show_once_it_opens() {
    const TOGGLE: &str = "pages-toggle-5";
    let inside = (pages::Kind::Toggle { open: false }, Some(5));
    let mut blocks = table_blocks(inside, &[&["When", "What"]]);
    let below_the_table = pages::PageBlock {
        id: 20,
        parent: Some(5),
        pos: vec![9],
        kind: pages::Kind::Paragraph,
        ..blocks[1].clone()
    };
    blocks.push(below_the_table);
    let mut cx = discussed(2000., |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, Tree::of(blocks)), 100));
        let commented = Commenters {
            asked: 1,
            by: vec![18],
        };
        view.open_page.talk.commenters = [(8, commented.clone()), (20, commented)].into();
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(8, 1), heard(20, 1)]);
    });
    for is_open in [false, true, false, true] {
        for block in [8, 20] {
            for part in ["comments", "commented-by-18"] {
                let mark = format!("pages-row-{block}-{part}");
                assert_eq!(cx.find(&mark).is_some(), is_open, "{mark}");
            }
        }
        cx.simulate_click(TOGGLE);
        cx.run_until_parked();
    }
}

#[test]
fn a_cells_open_comments_go_with_the_toggle_around_them() {
    let inside = (pages::Kind::Toggle { open: true }, Some(5));
    let tree = table_after(inside, &[&["When", "What"]]);
    let mut cx = discussed(2000., |view| {
        view.doc = Some(Doc::of(page(), Sync::of(1, 0, tree), 100));
        *view.open_page.talk.parts = Loadable::Ready(vec![heard(8, 1)]);
        view.open_page.talk.open = Some(8);
    });
    assert!(cx.find("pages-bubble-8").is_some());
    cx.simulate_click("pages-toggle-5");
    cx.run_until_parked();
    assert!(cx.find("pages-bubble-8").is_none());
}

#[test]
fn a_line_with_a_cell_changed_since_the_version_has_its_bar() {
    let (mut cx, pages) = on_two_cells(2000., false);
    let has_a_bar = |cx: &TestAppContext| {
        ["pages-row-6-7-changed", "pages-row-6-10-changed"].map(|bar| cx.find(bar).is_some())
    };
    assert_eq!(has_a_bar(&cx), [false, false]);
    cx.update(&pages, |view, _, cx| {
        view.open_page.history.changed = Rc::new([(11, 18)].into());
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(has_a_bar(&cx), [false, true]);
}
