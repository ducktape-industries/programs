//! A press by hand on a message leaves nothing behind: no lit row and no actions standing over it. The
//! keys and a screen reader choose a message, whose actions then stay, and Shift takes several. An edit
//! leaves them to the pointer. A press on a link in its words opens the link.
use super::full_width::at_a_desk;
use super::linear::reply;
use super::linked::{NOW, Works};
use super::threads::a_whole_page;
use super::*;
use conversations::{Block, Mark, Span};
use view::methods::{BlobSection, LinkPlace};
use view::testing::drawn_px;
use view::testing::laid::laid;

const LIST: &str = "chat-message-list";

fn presses(cx: &mut TestAppContext, message: &str, shift: bool) {
    let cell = format!("chat-message-{message}");
    let modifiers = view::Modifiers {
        shift,
        ..Default::default()
    };
    goes_down(cx, &cell, modifiers);
    cx.simulate_click_with(&cell, modifiers);
    cx.run_until_parked();
}

fn goes_down(cx: &mut TestAppContext, on: &str, modifiers: view::Modifiers) {
    let event = view::MouseDownEvent {
        modifiers,
        click_count: 1,
        ..Default::default()
    };
    cx.simulate_mouse_down(on, event);
    cx.run_until_parked();
}

fn ground(cx: &TestAppContext, message: &str) -> String {
    let card = cx.style(&format!("chat-message-{message}-card"));
    format!("{:?}", card.background)
}

fn actions_stand(cx: &TestAppContext, message: &str) -> bool {
    let only_drawn_where_they_stand = format!("chat-message-{message}-more-cell");
    cx.find(&only_drawn_where_they_stand).is_some()
}

fn taken(view: &Entity<Conversation>) -> usize {
    view.read(|chat| chat.copy_count())
}

#[test]
fn a_press_by_hand_on_a_message_leaves_nothing_lit_and_no_actions_standing() {
    let talk = Talk::new();
    (talk.replies.borrow_mut()).push(reply(4, 2, 8, "the one reply"));
    let (mut cx, view) = a_whole_page(talk);
    cx.simulate_resize(800., 600.);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_thread(InThread::under(2), cx)
    });
    cx.run_until_parked();
    for message in ["m1", "m4"] {
        let at_rest = ground(&cx, message);
        cx.simulate_hover(&format!("chat-message-{message}-row"), true);
        presses(&mut cx, message, false);
        assert_eq!(ground(&cx, message), at_rest, "{message}");
        assert!(!actions_stand(&cx, message), "{message}");
        assert_eq!(taken(&view), 0, "{message}");
    }
}

/// So the app builds the buttons as the pointer shows them, and not with every row.
#[test]
fn the_actions_only_the_pointer_shows_say_their_own_size() {
    let (cx, _, _) = opened();
    for message in ["m1", "m2", "m3"] {
        let strip = cx.style(&format!("chat-message-{message}-actions"));
        let shows = format!("{:?} {:?}", strip.visibility, strip.position);
        assert_eq!(shows, "Some(Hidden) Some(Absolute)", "{message}");
        let size = &strip.size;
        assert!(size.width.is_some() && size.height.is_some(), "{message}");
    }
}

/// A list cuts off what hangs over its top message, and what stands under the actions cannot be pressed.
/// A line is laid here as low as a letter is wide, so actions on one stand that much too high.
#[test]
fn the_actions_of_a_message_lie_on_its_authors_line_or_over_it_but_on_nothing_written_there() {
    let line = view::design::POINTER.body.line_h();
    let line = drawn_px(Some(line.into())).expect("how tall a line is drawn");
    for full_width in [true, false] {
        let works = Works::default();
        let talk = Talk::new();
        talk.rows.replace(vec![MsgRow {
            time: NOW,
            ..row(1, 8, "hello")
        }]);
        let (cx, _view) = at_a_desk(full_width, talk, |cx| works.serve(cx));
        let drawn = cx
            .find("chat-message-m1-row")
            .expect("the message is drawn");
        let mut stood = [false, false];
        for width in (160..=720).step_by(4) {
            let row = laid(drawn, cx.styles(), width as f32);
            let place = |part: &str| {
                let place = row.place(&format!("chat-message-m1-{part}"));
                place.unwrap_or_else(|| panic!("no {part} at {width}"))
            };
            let (strip, around, header) = (place("actions"), place("row"), place("header"));
            let too_high = (line - header.height()).max(0.);
            assert_eq!(around.right - strip.right, 8., "at {width}");
            let is_on_the_line = strip.bottom > header.top;
            stood[usize::from(is_on_the_line)] = true;
            for part in ["author", "time"] {
                let written = place(part);
                let is_clear = match is_on_the_line {
                    true => written.right <= strip.left && strip.top + too_high >= around.top,
                    false => strip.bottom <= written.top,
                };
                assert!(is_clear, "{part} at {width}: {written:?} {strip:?}");
            }
        }
        assert_eq!(stood, [true, true], "both are walked, {full_width}");
    }
}

#[test]
fn editing_a_message_leaves_its_actions_to_the_pointer() {
    let (mut cx, _view, _) = opened();
    let at_rest = ground(&cx, "m3");
    cx.simulate_click("chat-message-m3-more");
    cx.run_until_parked();
    assert!(actions_stand(&cx, "m3"), "the open menu keeps them");
    cx.simulate_click("chat-menu-edit");
    cx.run_until_parked();
    assert!(cx.find("chat-message-editing").is_some());
    assert_ne!(ground(&cx, "m3"), at_rest, "the row says which is edited");
    assert!(!actions_stand(&cx, "m3"));
    let strip = cx.style("chat-message-m3-actions");
    assert_eq!(format!("{:?}", strip.visibility), "Some(Hidden)");
}

#[test]
fn shift_takes_from_the_message_pressed_last_until_a_press_elsewhere() {
    let (mut cx, view, _) = opened();
    presses(&mut cx, "m1", false);
    presses(&mut cx, "m3", true);
    assert_eq!(taken(&view), 3);
    presses(&mut cx, "m2", false);
    assert_eq!(taken(&view), 0, "a press without Shift lets them go");
    presses(&mut cx, "m3", true);
    assert_eq!(taken(&view), 2, "from the one pressed last");
    presses(&mut cx, "m1", false);
    goes_down(&mut cx, "chat-panes", Default::default());
    presses(&mut cx, "m3", true);
    assert_eq!(taken(&view), 1, "nothing showed where it would start");
}

#[test]
fn enter_or_a_readers_press_chooses_a_message_until_the_next_or_a_press_by_hand() {
    let (mut cx, view, _) = opened();
    let at_rest = ground(&cx, "m3");
    let enter = |cx: &mut TestAppContext| {
        cx.simulate_focus(LIST);
        cx.simulate_key_down(LIST, "enter");
        cx.run_until_parked();
    };
    let reader = |cx: &mut TestAppContext| {
        cx.simulate_enter("chat-message-m3");
        cx.run_until_parked();
    };
    let ways: [&dyn Fn(&mut TestAppContext); 2] = [&enter, &reader];
    for chooses in ways {
        chooses(&mut cx);
        assert_ne!(ground(&cx, "m3"), at_rest);
        assert!(actions_stand(&cx, "m3"));
        chooses(&mut cx);
        assert_eq!(ground(&cx, "m3"), at_rest);
        assert!(!actions_stand(&cx, "m3"));
        chooses(&mut cx);
        cx.simulate_hover("chat-message-m3-row", true);
        presses(&mut cx, "m3", false);
        assert_eq!(ground(&cx, "m3"), at_rest);
        assert!(!actions_stand(&cx, "m3"));
        cx.simulate_hover("chat-message-m3-row", false);
        chooses(&mut cx);
        presses(&mut cx, "m1", true);
        assert_eq!(taken(&view), 3, "Shift takes from the one chosen");
        goes_down(&mut cx, "chat-panes", Default::default());
    }
}

fn leads(words: &str, to: &str) -> Span {
    Span {
        text: words.into(),
        marks: vec![Mark::Link(to.into())],
    }
}

#[test]
fn a_press_on_a_link_opens_it_at_once_wherever_it_leads() {
    let chain = session().chain_id;
    let here =
        |program: &str, path: &[&str]| ducklink::mint(&chain, program, path).expect("a link");
    let links = [
        "https://example.com/post".to_owned(),
        "duck://othernet-0f1e2d3c/@ducktape-industries/pages/7".to_owned(),
        links::conversation_link(&chain, &at(), Some(1)).expect("a message of this conversation"),
        here("ducktape-industries/files", &["shared", "notes.txt"]),
        here("ducktape-industries/pages", &["8"]),
        here("ducktape-industries/approvals", &["12"]),
    ];
    let listed: Vec<Span> = (links.iter())
        .flat_map(|link| [leads("the thing", link), Span::plain(", ")])
        .collect();
    let titled = vec![Span::plain("# "), leads("the post", &links[0])];
    for touch in [false, true] {
        let talk = Talk::new();
        talk.rows.borrow_mut().push(MsgRow {
            blocks: vec![
                Block::Paragraph(listed.clone()),
                Block::Paragraph(titled.clone()),
            ],
            ..row(4, 8, "")
        });
        let (mut cx, _, _) = open_on(talk, |_| {});
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let press = |cx: &mut TestAppContext, block: &str, at: usize| {
            cx.simulate_rich_click(block, at);
            cx.run_until_parked();
            cx.host().visited(LinkPlace::Here)
        };
        for at in 0..links.len() {
            let opened = press(&mut cx, "chat-message-m4-block-0", at);
            assert_eq!(opened, links[..=at], "touch: {touch}");
        }
        let opened = press(&mut cx, "chat-message-m4-block-1", 0);
        assert_eq!(opened.last(), Some(&links[0]), "touch: {touch}");
        assert_eq!(opened.len(), links.len() + 1, "a heading's too");
    }
}

#[test]
fn only_a_link_to_another_item_in_the_comments_asks_for_a_tab_on_a_computer() {
    let chain = session().chain_id;
    let page = at();
    let title = Address::of(page.resource.clone());
    let task = Address::of_root_key("ducktape-industries/task task 37").expect("a task");
    let here = ducklink::mint(&chain, &task.resource.program, &["37"]).expect("a link");
    let next_task = ducklink::mint(&chain, &task.resource.program, &["41"]).expect("a link");
    let room = Address::of(::chat::room("general"));
    let block = ducklink::mint(&chain, &page.resource.program, &["7", "9"]).expect("a link");
    let next = Address::of_root_key("ducktape-industries/pages page 8").expect("a page");
    let elsewhere = links::conversation_link(&chain, &next, Some(2)).expect("a link");
    let whole = ducklink::mint(&chain, &page.resource.program, &["8"]).expect("a link");
    let other = ducklink::mint(&chain, &page.resource.program, &["unplaced"]).expect("a link");
    let another = ducklink::mint(&chain, &page.resource.program, &["8", "23"]).expect("a link");
    let comment = links::conversation_link(&chain, &page, Some(2)).expect("a link");
    let chat = ducklink::mint(&chain, &room.resource.program, &["other"]).expect("a link");
    let away = "duck://othernet-0f1e2d3c/@ducktape-industries/pages/8".to_owned();
    for (at, touch, link, place) in [
        (&page, false, &another, LinkPlace::Beside),
        (&title, false, &another, LinkPlace::Beside),
        (&task, false, &next_task, LinkPlace::Beside),
        (&task, false, &here, LinkPlace::Here),
        (&page, false, &comment, LinkPlace::Here),
        (&page, false, &block, LinkPlace::Here),
        (&page, false, &elsewhere, LinkPlace::Beside),
        (&page, false, &whole, LinkPlace::Beside),
        (&page, false, &other, LinkPlace::Here),
        (&page, true, &another, LinkPlace::Here),
        (&page, false, &chat, LinkPlace::Here),
        (&page, false, &away, LinkPlace::Here),
        (&room, false, &chat, LinkPlace::Here),
        (&room, false, &another, LinkPlace::Here),
    ] {
        let talk = Talk::new();
        talk.rows.borrow_mut().push(MsgRow {
            root_key: at.root_key(),
            blocks: vec![Block::Paragraph(vec![leads("read this", link)])],
            ..row(4, 8, "")
        });
        // A room's link draws a card, which reads its program's manifest. The press is on the words.
        let (mut cx, _, _) = open_on(talk, |cx| cx.host().never::<BlobSection>());
        cx.simulate_touch(touch);
        let route = conversations::link::path(at, None).join("/");
        cx.host().stream::<HostRoute>().send(route);
        super::frame::framed(&mut cx, None, false);
        cx.simulate_rich_click("chat-message-m4-block-0", 0);
        cx.run_until_parked();
        assert_eq!(
            cx.host().visited(place).as_slice(),
            std::slice::from_ref(link),
            "from {at:?} to {link}, touch: {touch}"
        );
    }
}
