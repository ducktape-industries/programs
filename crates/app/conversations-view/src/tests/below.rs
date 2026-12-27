//! A thread open below its message, told from the original by a press on its replies: its own
//! ground, set in to the original's words, on a line from under the original's face.
use super::menus::holds;
use super::threads::{a_whole_page, room_of};
use super::*;
use conversations::frame::Given;
use view::StyleRefinement;
use view::methods::{Framing, FramingGiven};
use view::testing::drawn_px;
use view::wire::Node;

struct Below {
    cx: TestAppContext,
    view: Entity<Conversation>,
    theme: Theme,
}

fn opened_below(root: u64, touch: bool, dark: bool) -> Below {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(row(4, 7, "and a fourth"));
    talk.replies.borrow_mut().push(MsgRow {
        thread: Some(root),
        ..row(5, 8, "the one reply")
    });
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_theme(dark);
    framed(&mut cx, touch);
    cx.simulate_click(&format!("chat-message-m{root}-replies"));
    cx.run_until_parked();
    assert!(cx.has_text("the one reply"), "{:?}", cx.texts());
    let theme = cx.update(&view, |_, _, cx| *cx.global::<Theme>());
    assert_eq!(theme.dark, dark);
    Below { cx, view, theme }
}

pub(super) fn framed(cx: &mut TestAppContext, touch: bool) {
    cx.simulate_touch(touch);
    match touch {
        true => cx.simulate_resize(390., 640.),
        false => cx.simulate_resize(800., 600.),
    }
    cx.host().stream::<FramingGiven>().send(Framing {
        given: conversations::frame::encode(&Given::default()),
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

#[test]
fn an_original_stays_on_the_rooms_ground_and_its_replies_stand_on_their_own() {
    for (touch, dark) in [(false, true), (false, false), (true, true), (true, false)] {
        let Below { cx, view, theme } = opened_below(2, touch, dark);
        let field = match touch {
            true => format!("draft-{}/2/drop", room_of(&view)),
            false => "chat-thread-below-2".to_owned(),
        };
        assert_eq!(ground(&cx, "chat-thread-below-2"), Some(theme.surface));
        assert_eq!(ground(&cx, &field), Some(theme.surface));
        assert_eq!(ground(&cx, "chat-message-m2-unfolded"), None);
        let (original, reply) = match touch {
            true => (None, None),
            false => (Some(theme.background), Some(theme.surface)),
        };
        let row = match touch {
            true => "row",
            false => "card",
        };
        assert_eq!(ground(&cx, &format!("chat-message-m2-{row}")), original);
        assert_eq!(ground(&cx, &format!("chat-message-m3-{row}")), original);
        assert_eq!(ground(&cx, &format!("chat-message-m5-{row}")), reply);
    }
}

#[test]
fn a_line_from_under_the_originals_face_hangs_the_replies_where_its_words_begin() {
    for touch in [false, true] {
        let Below { cx, .. } = opened_below(2, touch, true);
        let row = match touch {
            true => "chat-message-m2-row",
            false => "chat-message-m2-card",
        };
        let column = parent(cx.node(row), "chat-message-m2-line")
            .expect("the line stands in the original's own row, and goes with it");
        let column = &cx.styles()[column.style().expect("the face's column")];
        let face = drawn_px(column.size.width).expect("the face's width");
        let row = cx.style(row);
        let line = cx.style("chat-thread-below-2-line");
        let edge = drawn_px(row.padding.left.map(Into::into));
        assert!(edge.is_some());
        assert_eq!(drawn_px(line.inset.left), edge);
        assert_eq!(drawn_px(line.size.width), Some(face));
        let hung = cx.style("chat-thread-below-2-hung");
        let set_in = drawn_px(hung.padding.left.map(Into::into)).expect("how far in it is set");
        let gap = drawn_px(row.gap.width.map(Into::into)).expect("the gap before the words");
        assert!(
            (set_in - face - gap).abs() < 0.02,
            "a reply's face stands where the original's words begin: {set_in}, {face} + {gap}"
        );
        assert!(cx.find("chat-message-m3-line").is_none());
    }
}

#[test]
fn hiding_the_thread_takes_its_line_away() {
    let Below { mut cx, .. } = opened_below(2, false, true);
    assert!(cx.find("chat-message-m2-line").is_some());
    cx.simulate_click("chat-message-m2-replies");
    cx.run_until_parked();
    assert!(cx.find("chat-thread-below-2").is_none());
    assert!(cx.find("chat-message-m2-line").is_none());
}

#[test]
fn a_threads_button_says_what_a_press_on_it_does() {
    for touch in [false, true] {
        let Below { mut cx, .. } = opened_below(2, touch, true);
        let is_called = |cx: &TestAppContext| {
            let name = cx
                .interactivity("chat-message-m2-replies")
                .aria
                .label
                .as_ref();
            name.map(ToString::to_string)
        };
        assert_eq!(is_called(&cx).as_deref(), Some("Hide thread"));
        assert!(cx.has_text("Hide thread"));
        assert!(!cx.has_text("Open thread"), "it hides the one open");
        cx.simulate_click("chat-message-m2-replies");
        cx.run_until_parked();
        assert!(cx.find("chat-thread-below-2").is_none());
        assert_eq!(is_called(&cx).as_deref(), Some("Open thread, 1 reply"));
        assert!(cx.has_text("1 reply"));
        assert_eq!(cx.has_text("Open thread"), !touch);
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
fn a_hairline_stands_over_the_replies_and_over_the_reply_field() {
    let hairline = StyleRefinement::default().border_t_1().border_widths.top;
    for touch in [false, true] {
        let Below { cx, view, .. } = opened_below(2, touch, true);
        let thread = cx.node("chat-thread-below-2");
        let reply = format!("draft-{}/2", room_of(&view));
        let written = format!("{reply}/editor");
        let mut parts = thread.children().iter();
        let field = match touch {
            true => cx.node(&format!("{reply}/drop")),
            false => (parts.find(|part| holds(part, &written))).expect("its reply field"),
        };
        for part in [thread, field] {
            let style = &cx.styles()[part.style().expect("a styled part")];
            assert_eq!(style.border_widths.top, hairline);
        }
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

    fn may_stand(&self) -> Option<f32> {
        let replies = list_in(self.cx.node("chat-thread-below-2")).expect("its replies list");
        let style = &self.cx.styles()[replies.style().expect("the list's style")];
        drawn_px(style.max_size.height)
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
