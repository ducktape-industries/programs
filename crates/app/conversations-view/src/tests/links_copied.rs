//! A right press or a held finger on a link opens the message's menu on that link, which copies its
//! address. Pressed anywhere else, the menu copies the only link a message has, and none of several.
use super::again::clicks;
use super::*;
use conversations::{Block, Mark, Span};
use view::methods::ClipboardWrite;
use view::wire::gpui::{MouseClickEvent, MouseUpEvent};

const TASK: &str = "duck://othernet-0f1e2d3c/@ducktape-industries/task/3203";
const INVITE: &str = "duck://othernet-0f1e2d3c/invite/2f7a9c?at=203.0.113.4#k=8d1e";
const WORDS: &str = "chat-message-m4-block-0";
const HEADING: &str = "chat-message-m4-block-1";
const ROW: &str = "chat-message-m4-row";

fn leads(words: &str, mark: Mark) -> Span {
    Span {
        text: words.into(),
        marks: vec![mark],
    }
}

fn link(words: &str, to: &str) -> Span {
    leads(words, Mark::Link(to.into()))
}

fn said(blocks: Vec<Block>, touch: bool) -> TestAppContext {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(MsgRow {
        blocks,
        ..row(4, 8, "")
    });
    let (mut cx, _, _) = open_on(talk, |_| {});
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    if touch {
        attachments::on_a_phone(&mut cx);
    }
    cx.run_until_parked();
    cx
}

fn two_links() -> Vec<Block> {
    vec![Block::Paragraph(vec![
        leads("@eddy", Mark::Mention(Principal::Account(8))),
        Span::plain(", open "),
        link("this link", TASK),
        Span::plain(" by "),
        link("this new invite", INVITE),
    ])]
}

fn by_hand() -> ClickEvent {
    let position = view::Point {
        x: px(200.),
        y: px(330.),
    };
    ClickEvent::Mouse(MouseClickEvent {
        down: Default::default(),
        up: MouseUpEvent {
            position,
            ..Default::default()
        },
    })
}

fn item(touch: bool) -> &'static str {
    match touch {
        true => "chat-actions-copy-pressed-link",
        false => "chat-menu-copy-link-address",
    }
}

/// Opens the menu on the link at `at` of the words, laid out where it stands on a phone.
fn opens_on(cx: &mut TestAppContext, (words, at): (&str, usize), touch: bool) {
    cx.simulate_rich_aux_click(words, at, &by_hand());
    cx.run_until_parked();
    if touch {
        lifted::laid(cx);
    }
}

fn copied(cx: &TestAppContext) -> Vec<String> {
    cx.host().requests::<ClipboardWrite>()
}

#[test]
fn a_menu_opened_on_a_link_copies_that_link_whole() {
    let titled = Block::Paragraph(vec![Span::plain("# "), link("the task", TASK)]);
    for touch in [false, true] {
        let mut blocks = two_links();
        blocks.push(titled.clone());
        let mut cx = said(blocks, touch);
        for (words, at, to) in [(WORDS, 2, INVITE), (WORDS, 1, TASK), (HEADING, 0, TASK)] {
            opens_on(&mut cx, (words, at), touch);
            clicks(&mut cx, item(touch));
            let last = copied(&cx).pop();
            assert_eq!(last.as_deref(), Some(to), "touch: {touch}");
            assert!(cx.find(item(touch)).is_none(), "the menu is put away");
        }
        let toast = words::copied(&words::LINK_ADDRESS);
        assert_eq!(
            cx.answers().last().map(|told| told.1.to_owned()),
            Some(toast)
        );
    }
}

#[test]
fn a_menu_opened_on_a_mention_or_beside_the_links_copies_none_of_several() {
    let mut cx = said(two_links(), false);
    opens_on(&mut cx, (WORDS, 0), false);
    assert!(cx.find("chat-menu-copy-link").is_some(), "the menu opens");
    assert!(cx.find(item(false)).is_none(), "a mention is no link");
    let mut cx = said(two_links(), false);
    again::opens_the_menu(&mut cx, ROW, false);
    assert!(cx.find("chat-menu-copy-link").is_some(), "the menu opens");
    assert!(
        cx.find(item(false)).is_none(),
        "which of the two is not said"
    );
}

#[test]
fn a_menu_opened_beside_the_link_after_one_opened_on_it_forgets_it() {
    for touch in [false, true] {
        let mut cx = said(two_links(), touch);
        opens_on(&mut cx, (WORDS, 1), touch);
        assert!(cx.find(item(touch)).is_some(), "touch: {touch}");
        match touch {
            true => lifted::held(&mut cx, "m4"),
            false => {
                cx.simulate_dismiss("chat-menu-overlay");
                cx.run_until_parked();
                again::opens_the_menu(&mut cx, ROW, false);
            }
        }
        if touch {
            lifted::laid(&mut cx);
        }
        assert!(cx.find(item(touch)).is_none(), "touch: {touch}");
    }
}

#[test]
fn a_menu_opened_anywhere_copies_the_only_link_a_message_has() {
    let one = || vec![Block::Paragraph(vec![link("this new invite", INVITE)])];
    let mut cx = said(one(), false);
    again::opens_the_menu(&mut cx, ROW, false);
    clicks(&mut cx, "chat-menu-copy-link-address");
    assert_eq!(copied(&cx), [INVITE]);
    let mut cx = said(one(), true);
    again::opens_the_menu(&mut cx, ROW, true);
    assert!(cx.find(item(true)).is_none(), "no link was held");
    clicks(&mut cx, "chat-actions-copy-link-address");
    assert_eq!(copied(&cx), [INVITE]);
}

#[test]
fn the_menu_key_on_a_link_opens_the_menu_on_it_in_its_pane() {
    let mut cx = said(two_links(), false);
    let by_the_keys = ClickEvent::Keyboard(Default::default());
    cx.simulate_rich_aux_click(WORDS, 2, &by_the_keys);
    cx.run_until_parked();
    clicks(&mut cx, item(false));
    assert_eq!(copied(&cx), [INVITE]);
}
