//! A thread open below its message by a press on its replies: comments on the original, said so and
//! counted under it, beside a line from under its face, each in a bubble under a face and a name a
//! step smaller.
use super::full_width::{self, IN_THE_THREAD, at_a_desk, at_work, page_wide, work};
use super::menus::holds;
use super::threads::{a_whole_page, a_whole_page_with, room_of, stage_pictures};
use super::*;
use crate::threads_open::{Share, box_tallest};
use agents_trait::ActivityState;
use conversations::Block;
use conversations::frame::Given;
use view::methods::{Framing, FramingGiven};
use view::testing::drawn_px;
use view::wire::Node;
use view::wire::gpui::FlexDirection;

struct Below {
    cx: TestAppContext,
    theme: Theme,
}

fn opened_below(root: u64, touch: bool, dark: bool) -> Below {
    opened_in(root, touch, dark, &Given::default())
}

fn opened_in(root: u64, touch: bool, dark: bool, given: &Given) -> Below {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(row(4, 7, "and a fourth"));
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(root),
        ..row(5, 8, "the one reply")
    });
    opened_on(talk, root, touch, dark, given)
}

fn opened_on(talk: Talk, root: u64, touch: bool, dark: bool, given: &Given) -> Below {
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_theme(dark);
    framed_as(&mut cx, touch, given);
    cx.simulate_click(&format!("chat-message-m{root}-replies"));
    cx.run_until_parked();
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
    let theme = cx.update(&view, |_, _, cx| *cx.global::<Theme>());
    assert_eq!(theme.dark, dark);
    Below { cx, theme }
}

pub(super) fn framed(cx: &mut TestAppContext, touch: bool) {
    framed_as(cx, touch, &Given::default());
}

fn framed_as(cx: &mut TestAppContext, touch: bool, given: &Given) {
    cx.simulate_touch(touch);
    match touch {
        true => cx.simulate_resize(390., 640.),
        false => cx.simulate_resize(800., 600.),
    }
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(given),
        hears: false,
        ..Framing::default()
    });
    cx.run_until_parked();
}

fn ground(cx: &TestAppContext, key: &str) -> Option<view::Hsla> {
    let fill = cx.style(key).background.as_ref()?;
    fill.color()?.as_solid()
}

fn parent<'a>(node: &'a Node, key: &str) -> Option<&'a Node> {
    let holds = node.children().iter().any(|child| child.key() == Some(key));
    match holds {
        true => Some(node),
        false => (node.children().iter()).find_map(|child| parent(child, key)),
    }
}

/// Whether something around `key` in `within` hides what is taller than it, with no way to scroll there.
fn cuts_off(cx: &TestAppContext, within: &Node, key: &str) -> bool {
    let around =
        (within.children().iter()).find(|part| holds(part, key) && part.key() != Some(key));
    around.is_some_and(|part| {
        let style = part.style().map(|style| &cx.styles()[style]);
        let hides = style.is_some_and(|style| format!("{:?}", style.overflow.y) == "Some(Hidden)");
        hides || cuts_off(cx, part, key)
    })
}

#[test]
fn a_thread_shares_its_box_among_all_that_opens_in_it_and_cuts_off_no_button() {
    for touch in [false, true] {
        let works = at_work();
        works.marks.borrow_mut().push(work(41, ActivityState::Held));
        let talk = Talk::new();
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            ..row(4, 7, "the one reply")
        });
        let (mut cx, view) = match touch {
            true => full_width::drawn(true, page_wide(), talk, |cx| works.serve(cx)),
            false => at_a_desk(true, talk, |cx| works.serve(cx)),
        };
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        cx.run_until_parked();
        let room = room_of(&view);
        let (reply, edit) = (format!("draft-{room}/2"), format!("edit-{room}-4"));
        stage_pictures(&mut cx, &view, &reply);
        cx.simulate_click(&format!("{IN_THE_THREAD}-fold"));
        cx.update(&view, |chat, window, cx| {
            let from = crate::Spot::Window((40., 100.));
            chat.open_menu(Pane::Thread(2), 4, crate::Mode::Editing, from, window, cx);
            cx.notify();
        });
        cx.run_until_parked();

        let cancel = format!("{edit}/cancel");
        let (fields, buttons) = match touch {
            true => (vec![&edit], vec!["send".to_owned(), cancel]),
            false => {
                let sends = [&edit, &reply].map(|key| format!("{key}/send"));
                (
                    vec![&edit, &reply],
                    [cancel].into_iter().chain(sends).collect(),
                )
            }
        };
        let share = view.read(|chat| chat.share(Pane::Thread(2)));
        let its_work = 1;
        let parts = fields.len() as u8 + its_work;
        assert_eq!(share, Share::OfTheBox { parts });
        let (_, pane) = cx.viewport();
        let texts = fields.iter().map(|key| format!("{key}/text"));
        let scrolling = texts.chain([format!("{IN_THE_THREAD}-rows")]);
        let tallest = scrolling.map(|part| (part, share.tallest(px(pane))));
        let whole = ("chat-thread-below-2".to_owned(), box_tallest(px(pane)));
        for (part, tallest) in tallest.chain([whole]) {
            let style = cx.style(&part);
            assert_eq!(style.max_size.height, Some(tallest.into()), "{part}");
            assert_eq!(format!("{:?}", style.overflow.y), "Some(Scroll)", "{part}");
        }
        let under = cx.node("chat-thread-below-2-under");
        assert_eq!(cx.style("chat-thread-below-2-under").flex_shrink, Some(0.));
        for button in buttons {
            assert!(holds(under, &button), "{button}");
            assert!(!cuts_off(&cx, under, &button), "{button}");
        }
    }
}

/// How many things in there have a rule over them and none at their left.
fn rules_across(cx: &TestAppContext, node: &Node) -> usize {
    let is_ruled = node.style().is_some_and(|style| {
        let widths = &cx.styles()[style].border_widths;
        widths.top.is_some() && widths.left.is_none()
    });
    let within = node.children().iter().map(|child| rules_across(cx, child));
    usize::from(is_ruled) + within.sum::<usize>()
}

fn whole_width() -> Given {
    Given {
        full_width: true,
        ..Given::default()
    }
}

fn padding_left(cx: &TestAppContext, key: &str) -> f32 {
    let left = drawn_px(cx.style(key).padding.left.map(Into::into));
    left.unwrap_or_else(|| panic!("{key} is not set in"))
}

fn is_in(cx: &TestAppContext, holder: &str, text: &str) -> bool {
    let words = super::statuses::words_in(cx.node(holder));
    words.iter().any(|said| said.contains(text))
}

fn face(cx: &TestAppContext, id: &str) -> f32 {
    let (face, avatar) = (
        format!("chat-message-{id}-face"),
        format!("chat-message-{id}-avatar"),
    );
    let drawn = match cx.find(&face) {
        Some(_) => face,
        None => avatar,
    };
    drawn_px(cx.style(&drawn).size.width).expect("the face's width")
}

#[test]
fn a_thread_stands_on_the_rooms_own_ground_with_no_rule_across_it() {
    for (touch, dark) in [(false, true), (false, false), (true, true), (true, false)] {
        let Below { cx, theme } = opened_below(2, touch, dark);
        for part in ["", "-hung"] {
            let part = format!("chat-thread-below-2{part}");
            assert_eq!(ground(&cx, &part), None, "{part}");
        }
        let across = rules_across(&cx, cx.node("chat-thread-below-2-hung"));
        assert_eq!(across, 0, "touch {touch}");
        let cards = ["m2", "m3", "m5"].map(|id| format!("chat-message-{id}-card"));
        for card in cards.iter().filter(|_| !touch) {
            assert_eq!(ground(&cx, card), Some(theme.background), "{card}");
        }
    }
}

#[test]
fn a_line_from_under_the_originals_face_hangs_the_replies_where_its_words_begin() {
    for touch in [false, true] {
        let Below { cx, .. } = opened_below(2, touch, true);
        let original = match touch {
            true => "chat-message-m2-row",
            false => "chat-message-m2-card",
        };
        let column = parent(cx.node(original), "chat-message-m2-line")
            .expect("the line stands in the original's own row, and goes with it");
        let column = &cx.styles()[column.style().expect("the face's column")];
        let face = drawn_px(column.size.width).expect("the face's width");
        let line = cx.style("chat-thread-below-2-line");
        assert_eq!(drawn_px(line.inset.left), Some(padding_left(&cx, original)));
        assert_eq!(drawn_px(line.size.width), Some(face));
        let set_in = padding_left(&cx, "chat-thread-below-2-hung");
        let gap = drawn_px(cx.style(original).gap.width.map(Into::into)).expect("its gap");
        assert!(
            (set_in - face - gap).abs() < 0.02,
            "a reply's face stands where the original's words begin: {set_in}, {face} + {gap}"
        );
        assert!(cx.find("chat-message-m3-line").is_none());
    }
}

#[test]
fn a_reply_says_all_it_says_in_one_bubble_and_what_is_told_of_it_stands_outside() {
    for touch in [false, true] {
        let talk = Talk::new();
        let blocks = vec![
            Block::paragraph("the one reply"),
            Block::Code {
                lang: None,
                text: "let it = 1;".into(),
            },
            Block::paragraph("and its end"),
        ];
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            rev: 1,
            blocks,
            ..row(5, 8, "the one reply")
        });
        let Below { cx, .. } = opened_on(talk, 2, touch, true, &Given::default());
        let bubble = "chat-message-m5-bubble";
        assert!(ground(&cx, bubble).is_some(), "touch {touch}");
        for said in ["the one reply", "and its end"] {
            assert!(is_in(&cx, bubble, said), "touch {touch}: {said}");
        }
        assert!(cx.has_text(&crate::words::EDITED), "touch {touch}");
        assert!(!is_in(&cx, bubble, &crate::words::EDITED), "touch {touch}");
    }
}

#[test]
fn only_a_reply_below_its_message_stands_in_a_bubble() {
    for (full_width, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let given = match full_width {
            true => whole_width(),
            false => Given::default(),
        };
        let whose = (full_width, touch);
        let Below { mut cx, .. } = opened_in(2, touch, true, &given);
        let bubble = |cx: &TestAppContext, id| {
            let bubble = format!("chat-message-{id}-bubble");
            cx.find(&bubble).is_some()
        };
        assert_eq!(bubble(&cx, "m5"), !full_width, "{whose:?}");
        for of_the_room in ["m1", "m2", "m3", "m4"] {
            assert!(!bubble(&cx, of_the_room), "{whose:?}: {of_the_room}");
        }
        cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
        cx.run_until_parked();
        assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
        assert!(!bubble(&cx, "m5"), "shown alone: {whose:?}");
    }
}

#[test]
fn a_bubble_stands_clear_of_the_one_it_goes_on_from() {
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows
            .borrow_mut()
            .push(row(4, 7, "goes on in the room"));
        let said = [(5, "the one reply"), (6, "and one more")];
        talk.replies
            .borrow_mut()
            .extend(said.map(|(seq, text)| MsgRow {
                thread: Some(2),
                ..row(seq, 8, text)
            }));
        let Below { cx, .. } = opened_on(talk, 2, touch, true, &Given::default());
        assert!(cx.find("chat-message-m6-header").is_none(), "it goes on");
        let over = |id: &str| {
            let part = match touch {
                true => format!("chat-message-{id}-row"),
                false => format!("chat-message-{id}-body"),
            };
            let room = drawn_px(cx.style(&part).padding.top.map(Into::into));
            room.expect("the room over it")
        };
        assert!(over("m6") > over("m4") + 2., "touch {touch}");
    }
}

#[test]
fn what_lies_across_a_hung_thread_begins_at_the_replies_faces_clear_of_the_line_they_hang_on() {
    for (full_width, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let talk = Talk::new();
        let said = [(5, 8, "the one reply"), (6, 9, "and a second")];
        talk.replies
            .borrow_mut()
            .extend(said.map(|(seq, author, text)| MsgRow {
                thread: Some(2),
                ..row(seq, author, text)
            }));
        let given = match full_width {
            true => whole_width(),
            false => Given::default(),
        };
        let Below { cx, .. } = opened_on(talk, 2, touch, true, &given);
        let whose = (full_width, touch);
        let part = match touch {
            true => "row",
            false => "card",
        };
        let faces = Some(padding_left(&cx, &format!("chat-message-m6-{part}")));

        let hung = cx.node("chat-thread-below-2-hung");
        let edge = parent(hung, "chat-thread-below-2-edge").expect("the edge a reader drags");
        let edge = &cx.styles()[edge.style().expect("the edge is set in")];
        assert_eq!(
            drawn_px(edge.padding.left.map(Into::into)),
            faces,
            "{whose:?}"
        );

        if full_width {
            let parting = cx.style("chat-message-m6-parting");
            assert!(parting.border_widths.bottom.is_some(), "{whose:?}");
            assert_eq!(drawn_px(parting.margin.left), faces, "{whose:?}");
        }
    }
}

#[test]
fn a_replys_face_is_smaller_than_the_originals() {
    for (full_width, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let given = match full_width {
            true => whole_width(),
            false => Given::default(),
        };
        let Below { cx, .. } = opened_in(2, touch, true, &given);
        let (reply, original) = (face(&cx, "m5"), face(&cx, "m2"));
        assert!(
            reply < original,
            "whole width {full_width}, touch {touch}: {reply} and {original}"
        );
    }
}

#[test]
fn a_reply_takes_the_rooms_own_head_where_its_thread_is_shown_alone() {
    for touch in [false, true] {
        let talk = Talk::new();
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            ..row(5, 9, "the one reply")
        });
        let Below { mut cx, .. } = opened_on(talk, 2, touch, true, &whole_width());
        let stacked = |cx: &TestAppContext| {
            let header = cx.style("chat-message-m5-header");
            header.flex_direction == Some(FlexDirection::Column)
        };
        let hung = face(&cx, "m5");
        assert!(!stacked(&cx), "a comment's head is one line, touch {touch}");
        cx.host().stream::<HostRoute>().send(a_whole_page_thread(2));
        cx.run_until_parked();
        assert!(face(&cx, "m5") > hung, "touch {touch}");
        assert_eq!(stacked(&cx), touch, "the time under the name");
    }
}

#[test]
fn a_reply_names_its_agent_and_leaves_who_manages_it_to_the_original() {
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows.borrow_mut().push(row(4, 21, "an agent's post"));
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(4),
            ..row(5, 21, "the one reply")
        });
        let (mut cx, _) = a_whole_page_with(talk, |cx| {
            let tech = super::said_alone::agent(21, "tech");
            roster(cx, vec![person(7, "eddy"), person(8, "orthory"), tech]);
        });
        framed(&mut cx, touch);
        cx.simulate_click("chat-message-m4-replies");
        cx.run_until_parked();
        assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
        assert!(cx.find("chat-message-m4-badge").is_some());
        assert!(cx.find("chat-message-m5-badge").is_none());
        assert!(cx.find("chat-message-m5-author").is_some());
    }
}

#[test]
fn a_day_is_said_among_replies_over_the_words_it_begins_where_it_is_not_the_originals() {
    const DAY: u64 = 86_400_000;
    const NOON: u64 = 20_000 * DAY + DAY / 2;
    for (full_width, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let talk = Talk::new();
        talk.rows.borrow_mut()[1].time = NOON;
        let said = [
            (5, NOON + 1, "the one reply"),
            (6, NOON + DAY, "the next day"),
            (7, NOON + DAY + 1, "and still"),
        ];
        talk.replies
            .borrow_mut()
            .extend(said.map(|(seq, time, text)| MsgRow {
                thread: Some(2),
                time,
                ..row(seq, 8, text)
            }));
        let given = match full_width {
            true => whole_width(),
            false => Given::default(),
        };
        let Below { cx, .. } = opened_on(talk, 2, touch, true, &given);
        let whose = (full_width, touch);
        let says = [5, 6, 7].map(|seq| cx.find(&format!("chat-day-m{seq}")).is_some());
        assert_eq!(says, [false, true, false], "{whose:?}");

        let part = match touch {
            true => "row",
            false => "card",
        };
        let reply = format!("chat-message-m6-{part}");
        let gap = drawn_px(cx.style(&reply).gap.width.map(Into::into));
        let before_the_words = match full_width {
            true => 0.,
            false => face(&cx, "m6") + gap.expect("the reply's gap"),
        };
        let off = padding_left(&cx, "chat-day-m6") - padding_left(&cx, &reply) - before_the_words;
        assert!(off.abs() < 0.02, "{whose:?}: {off}");
    }
}

#[test]
fn a_label_under_the_original_counts_its_replies_in_line_with_their_faces_and_hides_them() {
    for (full_width, touch) in [(false, false), (false, true), (true, false), (true, true)] {
        let given = match full_width {
            true => whole_width(),
            false => Given::default(),
        };
        let whose = (full_width, touch);
        let Below { mut cx, .. } = opened_in(2, touch, true, &given);
        assert!(cx.has_text("1 reply") & cx.has_text("Hide"), "{whose:?}");
        let label = &cx.interactivity("chat-message-m2-replies").aria.label;
        let does = label.as_deref().unwrap_or_default();
        assert!(does.starts_with("Hide 1 reply"), "{whose:?}: {does}");
        assert!(cx.find("chat-thread-below-2-line").is_some(), "{whose:?}");

        cx.simulate_click("chat-message-m2-replies");
        cx.run_until_parked();
        for gone in ["chat-thread-below-2", "chat-message-m2-line"] {
            assert!(cx.find(gone).is_none(), "{whose:?}: {gone}");
        }
        assert!(cx.has_text("1 reply") & !cx.has_text("Hide"), "{whose:?}");
    }
}

#[test]
fn a_thread_opened_to_write_its_first_reply_can_be_hidden() {
    for touch in [false, true] {
        let (mut cx, view) = a_whole_page(Talk::new());
        framed(&mut cx, touch);
        assert!(cx.find("chat-message-m2-replies").is_none());
        cx.update(&view, |chat, _, cx| {
            cx.notify();
            chat.reply_in_thread(InThread::under(2), cx);
        });
        cx.run_until_parked();
        assert!(cx.find("chat-thread-below-2").is_some());
        cx.simulate_click("chat-message-m2-replies");
        cx.run_until_parked();
        assert!(cx.find("chat-thread-below-2").is_none());
    }
}

#[test]
fn an_original_that_goes_on_its_authors_run_hangs_its_line_with_no_face_of_its_own() {
    for touch in [false, true] {
        let Below { cx, .. } = opened_below(4, touch, true);
        assert!(cx.find("chat-message-m4-avatar").is_none());
        assert!(cx.find("chat-message-m4-line").is_some());
        assert!(cx.find("chat-thread-below-4-line").is_some());
    }
}

#[test]
fn a_folded_run_of_a_programs_posts_folds_the_thread_open_under_its_first() {
    for touch in [false, true] {
        let talk = Talk::new();
        *talk.rows.borrow_mut() = (1..=3).map(|seq| row(seq, 9, "a check passed")).collect();
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(1),
            ..row(4, 7, "the one reply")
        });
        let (mut cx, _, _) = open_on(talk, |cx| {
            let mut program = person(9, "ci");
            program.control = identity::Control::System {
                program: "ci".into(),
            };
            roster(cx, vec![person(7, "eddy"), program]);
        });
        let route = conversations::link::path(&Address::of(a_page()), None).join("/");
        cx.host().stream::<HostRoute>().send(route);
        framed(&mut cx, touch);
        for (press, shown) in [
            ("chat-burst-m1-toggle", false),
            ("chat-message-m1-replies", true),
            ("chat-burst-m1-toggle", false),
            ("chat-burst-m1-toggle", true),
        ] {
            cx.simulate_click(press);
            cx.run_until_parked();
            assert_eq!(cx.find("chat-thread-below-1").is_some(), shown, "{press}");
            assert_eq!(cx.find("chat-message-m1-line").is_some(), shown, "{press}");
        }
    }
}

#[test]
fn a_message_under_an_open_thread_says_whose_it_is_though_its_author_goes_on() {
    const SAID: u64 = 1_790_264_527_000;
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows.borrow_mut().extend([
            MsgRow {
                time: SAID,
                ..row(4, 8, "heyhey")
            },
            MsgRow {
                time: SAID + 21_000,
                ..row(5, 8, "that was fast")
            },
        ]);
        talk.replies.borrow_mut().push(MsgRow {
            thread: Some(4),
            time: SAID + 9_000,
            ..row(6, 7, "the one reply")
        });
        let named = |cx: &TestAppContext| {
            let parts = ["author", "time"].map(|part| format!("chat-message-m5-{part}"));
            parts.map(|part| cx.find(&part).is_some())
        };
        let Below { mut cx, .. } = opened_on(talk, 4, touch, true, &Given::default());
        assert_eq!(named(&cx), [true, true], "open, touch {touch}");
        cx.simulate_click("chat-message-m4-replies");
        cx.run_until_parked();
        assert_eq!(named(&cx), [false, false], "hidden, touch {touch}");
        cx.simulate_click("chat-message-m4-replies");
        cx.run_until_parked();
        assert_eq!(named(&cx), [true, true], "open again, touch {touch}");
    }
}

/// A thread whose edge the reader drags, and the host that tells how tall it drew the replies.
struct Dragged {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
}

impl Dragged {
    fn on_a_page(touch: bool) -> Self {
        let talk = Talk::new();
        let (mut cx, view) = a_whole_page(talk.clone());
        framed(&mut cx, touch);
        Self { cx, view, talk }
    }

    fn folds_or_unfolds(&mut self) {
        self.cx.update(&self.view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx)
        });
        self.cx.run_until_parked();
    }

    fn lands(&mut self, reply: MsgRow) {
        self.talk.replies.borrow_mut().push(MsgRow {
            thread: Some(2),
            ..reply
        });
        moved(&mut self.cx);
    }

    fn is_drawn(&mut self, tall: f32) {
        let size = (700., tall);
        (self.cx).simulate_bounds("chat-thread-below-2-replies", (0., 0.), size);
        self.cx.run_until_parked();
    }

    fn is_drawn_anew(&mut self, tall: f32) {
        let before_its_width_is_known = 0.;
        self.is_drawn(before_its_width_is_known);
        self.is_drawn(tall);
    }

    fn edge_moves(&mut self, dy: f64) {
        self.cx.simulate_drag("chat-thread-below-2-edge", 0., dy);
        self.cx.run_until_parked();
    }

    /// How tall the replies may stand by themselves, else with their field.
    fn may_stand(&self) -> Option<f32> {
        let thread = self.cx.node("chat-thread-below-2");
        let replies = list_in(thread).expect("its replies list");
        let tallest = |node: &Node| {
            let style = &self.cx.styles()[node.style().expect("a style")];
            drawn_px(style.max_size.height)
        };
        tallest(replies).or_else(|| tallest(thread))
    }
}

#[test]
fn a_thread_whose_edge_was_dragged_before_its_first_reply_shows_that_reply() {
    for (touch, dy) in [(false, 3.), (false, -3.), (true, 3.), (true, -3.)] {
        let mut thread = Dragged::on_a_page(touch);
        thread.folds_or_unfolds();
        thread.is_drawn(0.);
        thread.edge_moves(dy);
        thread.lands(row(4, 8, "the first reply"));
        thread.is_drawn_anew(60.);
        let tallest = thread.may_stand();
        assert!(tallest > Some(300.), "{tallest:?} after a drag of {dy}");
        assert!(thread.cx.has_text("the first reply"));
    }
}

#[test]
fn a_thread_keeps_the_height_it_was_dragged_to_when_it_is_folded_and_opened_again() {
    for touch in [false, true] {
        let mut thread = Dragged::on_a_page(touch);
        thread.lands(row(4, 8, "the first reply"));
        thread.folds_or_unfolds();
        thread.is_drawn_anew(300.);
        thread.edge_moves(-50.);
        assert_eq!(thread.may_stand(), Some(250.));

        let at = room_of(&thread.view);
        super::writing::post_at(&mut thread.cx, &thread.view, &at, Some(2), "mine");
        let mine = thread.talk.posted.borrow().iter().find_map(|op| match op {
            conversations::Op::Post { message_id, .. } => Some(message_id.clone()),
            _ => None,
        });
        thread.lands(MsgRow {
            message_id: mine.expect("the reply was posted"),
            ..row(5, 7, "mine")
        });
        thread.is_drawn(250.);
        assert_eq!(thread.may_stand(), Some(250.), "the reader's own landed");

        thread.folds_or_unfolds();
        assert!(thread.cx.find("chat-thread-below-2").is_none());
        thread.folds_or_unfolds();
        thread.is_drawn_anew(250.);
        assert_eq!(thread.may_stand(), Some(250.), "opened again");
        assert!(thread.cx.has_text("the first reply"));
        assert!(thread.cx.has_text("mine"));
    }
}
