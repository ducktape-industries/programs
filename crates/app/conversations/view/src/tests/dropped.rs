//! Files let go anywhere over a pane go to the message its box writes: a room's, a thread's open
//! below its message or one framed alone, under a pointer and on a phone, over what keeps the
//! pointer in it too.
use super::attachments::on_a_phone;
use super::floating::{STANDS, over_a_screen};
use super::full_width::{at_a_desk, at_work, drawn, page_wide};
use super::staged_pictures::{chips, reads_the_device, stages, under};
use super::voices::Kept;
use super::*;
use conversations::Posting;
use view::methods::{OpPut, Picked, Putting};
use view::testing::laid::laid;
use view::wire::Node;
use view::wire::gpui::Overflow;

pub(super) fn with_a_reply() -> Talk {
    let talk = Talk::new();
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(2),
        ..row(5, 8, "the one reply")
    });
    talk
}

fn on_a_page(talk: Talk, touch: bool) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, |cx| Kept::default().serve(cx));
    if touch {
        on_a_phone(&mut cx);
    }
    let page = conversations::link::path(&Address::of(a_page()), None);
    cx.host().stream::<HostRoute>().send(page.join("/"));
    cx.run_until_parked();
    (cx, view)
}

pub(super) fn pane(touch: bool) -> &'static str {
    match touch {
        true => "chat-room-place",
        false => "chat-room",
    }
}

fn lets_go_over(cx: &mut TestAppContext, key: &str) {
    let notes = Picked {
        file: 3,
        name: "notes.pdf".into(),
        size: 3,
    };
    cx.simulate_file_drop(key, vec![notes]);
    cx.run_until_parked();
}

fn takes(cx: &TestAppContext, key: &str) -> bool {
    cx.interactivity(key).on_file_drop.is_some()
}

fn staged(view: &Entity<Conversation>, thread: Option<u64>) -> usize {
    chips(view, &under(view, thread)).len()
}

fn lights(cx: &TestAppContext, key: &str) -> bool {
    let over_the_rest = cx.node(key).children().last();
    let layer = over_the_rest.and_then(Node::interactivity);
    layer.is_some_and(|layer| layer.file_drag_over.is_some())
}

fn that_keep_the_pointer(node: &Node) -> Vec<String> {
    let keeps = node
        .interactivity()
        .is_some_and(|held| held.occlude || held.block_mouse_except_scroll);
    let own = keeps.then(|| {
        node.key()
            .expect("what keeps the pointer has a name")
            .into()
    });
    let within = node.children().iter().flat_map(that_keep_the_pointer);
    own.into_iter().chain(within).collect()
}

fn every_part_that_keeps_the_pointer_takes_files(
    cx: &mut TestAppContext,
    view: &Entity<Conversation>,
    expected: &[&str],
) {
    let parts = that_keep_the_pointer(cx.root());
    for part in expected {
        assert!(parts.iter().any(|key| key == part), "{part} in {parts:?}");
    }
    let count = |view: &Entity<Conversation>| staged(view, None) + staged(view, Some(2));
    for part in parts {
        let before = count(view);
        lets_go_over(cx, &part);
        assert_eq!(count(view), before + 1, "{part}");
    }
}

#[test]
fn the_way_to_the_newest_keeps_the_pointer_from_the_row_behind_it() {
    for touch in [false, true] {
        let (mut cx, view) = on_a_page(with_a_reply(), touch);
        cx.update(&view, |chat, _, cx| {
            chat.room.as_mut().expect("the page is open").at_tail = false;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.find("chat-jump-latest-button").is_some());
        let parts = that_keep_the_pointer(cx.root());
        assert!(parts.iter().any(|key| key == "over-the-rows"), "{parts:?}");
    }
}

#[test]
fn a_part_of_a_pane_that_keeps_the_pointer_hands_files_to_the_pane() {
    let works = at_work();
    let (mut cx, view) = at_a_desk(true, with_a_reply(), |cx| {
        works.serve(cx);
        Kept::default().serve(cx);
    });
    cx.simulate_click("chat-message-m2-replies");
    cx.update(&view, |chat, _, cx| {
        chat.copy = Some(crate::state::CopyRange {
            pane: Pane::Timeline,
            anchor: 1,
            head: Some(1),
        });
        cx.notify();
    });
    cx.run_until_parked();
    let parts = [
        "chat-message-m1-actions",
        "chat-message-m5-actions",
        "chat-selection-bar",
        "chat-room-foot",
        "chat-room-compose",
        "chat-thread-below-2",
    ];
    every_part_that_keeps_the_pointer_takes_files(&mut cx, &view, &parts);

    let (mut cx, view) = drawn(true, page_wide(), with_a_reply(), reads_the_device);
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    let reply = under(&view, Some(2));
    let pictures = stages(&mut cx, &view, &reply, &["one.png"]);
    let picture = format!("{}/picture", pictures[0]);
    let send = format!("{}/right", reply.key());
    let parts = ["chat-thread-below-2", send.as_str(), picture.as_str()];
    every_part_that_keeps_the_pointer_takes_files(&mut cx, &view, &parts);
}

#[test]
fn files_let_go_over_a_message_go_to_the_rooms_new_message() {
    for touch in [false, true] {
        let (mut cx, view) = on_a_page(Talk::new(), touch);
        assert!(lights(&cx, pane(touch)));
        lets_go_over(&mut cx, "chat-message-m2-row");
        assert_eq!(staged(&view, None), 1);
        assert!(cx.has_text("notes.pdf"), "{:?}", cx.texts());
        lets_go_over(&mut cx, pane(touch));
        assert_eq!(staged(&view, None), 2);
    }
}

#[test]
fn files_let_go_over_a_thread_below_its_message_go_to_its_reply() {
    for touch in [false, true] {
        let (mut cx, view) = on_a_page(with_a_reply(), touch);
        cx.simulate_click("chat-message-m2-replies");
        cx.run_until_parked();
        assert!(lights(&cx, "chat-thread-below-2"));
        lets_go_over(&mut cx, "chat-message-m5-row");
        assert_eq!((staged(&view, Some(2)), staged(&view, None)), (1, 0));
        lets_go_over(&mut cx, "chat-message-m3-row");
        assert_eq!((staged(&view, Some(2)), staged(&view, None)), (1, 1));
    }
}

#[test]
fn files_let_go_over_a_thread_framed_alone_go_to_its_reply() {
    for touch in [false, true] {
        let (mut cx, view) = on_a_page(with_a_reply(), touch);
        super::below::framed(&mut cx, touch);
        let thread = a_whole_page_thread(2);
        cx.host().stream::<HostRoute>().send(thread);
        cx.run_until_parked();
        view.read(|chat| assert_eq!(chat.alone(), Some(2)));
        lets_go_over(&mut cx, "chat-message-m5-row");
        assert_eq!(staged(&view, Some(2)), 1);
    }
}

#[test]
fn a_place_the_reader_may_not_write_in_takes_no_files() {
    let closed = Access {
        posting: Posting::Closed,
        ..Access::OPEN
    };
    for (access, may_write) in [(closed, false), (Access::OPEN, true)] {
        for touch in [false, true] {
            let talk = with_a_reply();
            *talk.access.borrow_mut() = Some(access.clone());
            let (mut cx, _view) = on_a_page(talk, touch);
            cx.simulate_click("chat-message-m2-replies");
            cx.run_until_parked();
            for pane in [pane(touch), "chat-thread-below-2"] {
                assert_eq!(takes(&cx, pane), may_write, "{pane}");
                assert_eq!(lights(&cx, pane), may_write, "{pane}");
            }
        }
    }
}

#[test]
fn on_a_phone_an_edit_in_the_place_of_the_new_message_takes_no_files() {
    let (mut cx, _view) = on_a_page(Talk::new(), true);
    assert!(takes(&cx, pane(true)));
    lifted::held(&mut cx, "m1");
    lifted::laid(&mut cx);
    cx.simulate_click("chat-actions-edit");
    cx.run_until_parked();
    assert!(!takes(&cx, pane(true)));
    assert!(!lights(&cx, pane(true)));
}

#[test]
fn four_files_can_be_counted_read_and_removed_inside_the_field_before_sending() {
    for touch in [false, true] {
        for (floats, thread) in [(true, None), (false, None), (false, Some(2))] {
            let (mut cx, view) = on_a_page(with_a_reply(), touch);
            if floats {
                super::full_width::framed(&mut cx, &over_a_screen(STANDS));
            }
            let over = match thread {
                Some(_) => {
                    cx.simulate_click("chat-message-m2-replies");
                    cx.run_until_parked();
                    "chat-thread-below-2"
                }
                None => pane(touch),
            };
            let target = under(&view, thread);
            let names = [
                "spring-menu.zip",
                "december-receipts.zip",
                "deliveries.ics",
                "regulars.vcf",
            ];
            let picked = names.into_iter().zip(3..).map(|(name, file)| Picked {
                name: name.into(),
                file,
                size: 279,
            });
            cx.simulate_file_drop(over, picked.collect());
            cx.run_until_parked();
            let cards = chips(&view, &target);
            assert_eq!(cards.len(), 4);
            let files = format!("{}/files", target.key());
            let overflow = &cx.style(&files).overflow;
            assert_eq!(overflow.y, Some(Overflow::Scroll));
            assert_ne!(overflow.x, Some(Overflow::Scroll));
            let puts = cx.host().stream::<OpPut>();
            puts.send(Putting::Sent(20));
            cx.run_until_parked();
            let counted = |cx: &TestAppContext, total: &str| {
                assert!(!cx.has_text(total));
                assert_eq!(cx.interactivity(&files).aria.label.as_deref(), Some(total));
            };
            counted(&cx, "4 files");
            assert!(cx.find(&format!("{}/progress", cards[0])).is_some());
            puts.send(Putting::Held(vec![[9; 32]]));
            cx.run_until_parked();
            let layout = laid(cx.node(&files), cx.styles(), 216.);
            let list = layout.place(&files).unwrap();
            assert_eq!(list.width(), 216.);
            let words = layout.said();
            counted(&cx, "4 files");
            assert!(words.iter().any(|line| line.says == "279 bytes"));
            let mut top = list.top;
            for (card, name) in cards.iter().zip(names) {
                let row = layout.place(card).unwrap();
                assert!(row.top >= top && row.right <= list.right);
                top = row.bottom;
                let remove = format!("{card}/remove");
                let close = layout.place(&remove).unwrap();
                assert!(close.right <= list.right && close.width() > 0.);
                let label = format!("Remove {name}");
                assert_eq!(
                    cx.interactivity(&remove).aria.label.as_deref(),
                    Some(label.as_str())
                );
                assert!(words.iter().any(|line| line.says == name));
            }
            assert!(top > list.bottom);
            for (at, total) in [(2, "3 files"), (0, "2 files"), (3, "1 file")] {
                cx.simulate_click(&format!("{}/remove", cards[at]));
                cx.run_until_parked();
                counted(&cx, total);
                assert!(cx.find(&cards[at]).is_none());
            }
            cx.simulate_click(&format!("{}/remove", cards[1]));
            cx.run_until_parked();
            assert!(cx.find(&files).is_none());
        }
    }
}

#[test]
fn a_long_file_name_wraps_above_its_status_beside_its_remove_button() {
    let (mut cx, view) = on_a_page(Talk::new(), true);
    let name = format!("{}-final.zip", "spring-menu-".repeat(7));
    let picked = Picked {
        file: 4,
        name: name.clone(),
        size: 50,
    };
    cx.simulate_file_drop(pane(true), vec![picked]);
    cx.run_until_parked();
    let draft = under(&view, None);
    let card = &chips(&view, &draft)[0];
    let shelf = format!("{}/files", draft.key());
    let layout = laid(cx.node(&shelf), cx.styles(), 180.);
    let line = layout
        .said()
        .into_iter()
        .find(|line| line.says == name)
        .unwrap();
    let status = layout.place(&format!("{card}/status")).unwrap();
    let remove = layout.place(&format!("{card}/remove")).unwrap();
    assert!(line.drawn.height() > view::testing::laid::LETTER);
    assert!(line.drawn.bottom <= status.top);
    assert!(line.drawn.right <= remove.left && remove.right <= 180.);
}
