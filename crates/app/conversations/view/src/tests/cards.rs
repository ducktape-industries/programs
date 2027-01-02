//! A bare link to a message at a page's block draws as the link card, the block's name over the
//! message as it reads now, opening the page at the message; a notice with no subject linking it
//! draws as a remark, the block's line quoted over the comment, on any host and on a phone.
use super::*;
use conversations::message::Status;
use conversations::view::Names;
use conversations::{Block, Mark, Notice, Part, Span};
use view::methods::LinkPlace;

fn block(id: &str) -> Address {
    Address::at(a_page(), vec![Part::new("block", id)])
}

pub(super) fn comment_link(block_id: &str) -> String {
    links::conversation_link(&session().chain_id, &block(block_id), Some(2)).expect("a link")
}

/// A page's own link to a comment, by the block it stands at and its number there.
fn pages_link(tail: &[&str]) -> String {
    ducklink::mint(&session().chain_id, "ducktape-industries/pages", tail).expect("a link")
}

pub(super) fn linked_at(link: &str) -> Option<(Address, Option<u64>)> {
    if link == pages_link(&["7", "9", "2"]) {
        return Some((block("9"), Some(2)));
    }
    if link == pages_link(&["7", "9"]) {
        return Some((block("9"), None));
    }
    let next = conversations::Resource::new("ducktape-industries/pages", "page", "8");
    if link == pages_link(&["8"]) {
        return Some((Address::of(next), None));
    }
    if link == pages_link(&["8", "23"]) {
        return Some((Address::at(next, vec![Part::new("block", "23")]), None));
    }
    for id in ["37", "41"] {
        let task = conversations::Resource::new("ducktape-industries/task", "task", id);
        if ducklink::mint(&session().chain_id, &task.program, &[id]).as_deref() == Some(link) {
            return Some((Address::of(task), None));
        }
    }
    None
}

fn with_a_row_linking(link: &str) -> Talk {
    let talk = Talk::new();
    let linking = MsgRow {
        blocks: vec![Block::Paragraph(vec![Span {
            text: link.into(),
            marks: vec![Mark::Link(link.into())],
        }])],
        ..row(4, 8, link)
    };
    talk.rows.borrow_mut().push(linking);
    talk
}

pub(super) fn activity(link: &str) -> Notice {
    let (_, path) = (link.split_once("://"))
        .and_then(|(_, rest)| rest.split_once('/'))
        .expect("a link's path");
    Notice {
        kind: "activity".into(),
        group: "comment".into(),
        subject: String::new(),
        link: Some(path.into()),
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    }
}

pub(super) fn with_an_activity_notice_linking(link: &str) -> Talk {
    let talk = Talk::new();
    let noticing = MsgRow {
        blocks: vec![Block::Notice(activity(link))],
        ..row(4, 8, "")
    };
    talk.rows.borrow_mut().push(noticing);
    talk
}

fn drawn_with_embeds(talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    drawn_with_embeds_on(talk, |_| {})
}

fn drawn_with_embeds_on(
    talk: Talk,
    answers: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, answers);
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_comment_link_draws_its_block_over_the_comment_and_opens_the_page_at_the_comment() {
    let link = comment_link("9");
    for touch in [false, true] {
        let (mut cx, view) = drawn_with_embeds(with_a_row_linking(&link));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.has_text("Ship the comment row"));
        assert!(cx.has_text("ada: looks right"));
        view.read(|chat| {
            let card = chat.message_card(&link).expect("a message link's card");
            assert_eq!(card.title.as_deref(), Some("Ship the comment row"));
            assert_eq!(card.caption.as_deref(), Some("ada: looks right"));
        });
        cx.simulate_click(&format!("{CARD}-open"));
        cx.run_until_parked();
        let visited = cx.host().visited(LinkPlace::Beside);
        assert_eq!(visited, std::slice::from_ref(&link));
    }
}

#[test]
fn a_message_another_programs_own_link_names_draws_as_its_card_once_that_program_says_so() {
    let link = pages_link(&["7", "9", "2"]);
    let (cx, view) = drawn_with_embeds(with_a_row_linking(&link));
    assert!(cx.has_text("Ship the comment row"), "{:?}", cx.texts());
    assert!(cx.has_text("ada: looks right"), "{:?}", cx.texts());
    view.read(|chat| assert!(chat.message_card(&link).is_some()));
    let names_no_message = pages_link(&["7", "9"]);
    let (_cx, view) = drawn_with_embeds(with_a_row_linking(&names_no_message));
    view.read(|chat| {
        assert!(chat.message_card(&names_no_message).is_none());
        assert!(!chat.reads_which_message(&names_no_message));
    });
}

#[test]
fn a_card_whose_message_was_refused_still_says_its_place() {
    let link = comment_link("9");
    let talk = with_a_row_linking(&link);
    let answering = talk.clone();
    let refused = |cx: &mut TestAppContext| super::quotes::with_quotes_unread(&answering, cx);
    let (_cx, view) = drawn_with_embeds_on(talk, refused);
    view.read(|chat| {
        let card = chat.message_card(&link).expect("a message link's card");
        assert_eq!(card.title.as_deref(), Some("Ship the comment row"));
        assert_eq!(card.caption, None);
    });
}

const TASKS_ACCOUNT: u64 = 904;

fn who_is_here() -> Vec<identity::Account> {
    let task = super::heard_news::a_program(TASKS_ACCOUNT, "ducktape-industries/task");
    vec![person(7, "eddy"), person(8, "ada"), task]
}

fn quoting(talk: &Talk, by: u64, notice: Notice) -> impl FnOnce(&mut TestAppContext) + use<> {
    let answering = talk.clone();
    let told = MsgRow {
        blocks: vec![Block::Notice(notice)],
        ..row(2, by, "")
    };
    move |cx: &mut TestAppContext| {
        roster(cx, who_is_here());
        cx.host()
            .handle::<Ask<::conversations::Conversations>>(move |query| {
                let conversations::Query::Quotes { sources, .. } = query else {
                    return Ok(answering.answer(query));
                };
                let quoted = sources
                    .into_iter()
                    .map(|source| (source, Some(told.clone())));
                Ok(conversations::Reply::Quoted(page(quoted.collect())))
            });
    }
}

#[test]
fn a_card_of_a_programs_notice_names_no_author_and_anyone_elses_is_theirs() {
    let link = pages_link(&["7", "9", "2"]);
    let titled = "Ship the comment row";
    let opened = "Opened for ada";
    for (by, subject, detail, captioned) in [
        (TASKS_ACCOUNT, titled, "", None),
        (TASKS_ACCOUNT, titled, opened, Some(opened)),
        (
            TASKS_ACCOUNT,
            "Moved",
            "to Friday",
            Some("Moved — to Friday"),
        ),
        (8, "Moved", "to Friday", Some("ada: Moved — to Friday")),
        (8, titled, "", Some("ada")),
    ] {
        let notice = Notice {
            subject: subject.into(),
            detail: detail.into(),
            ..activity(&link)
        };
        let talk = with_a_row_linking(&link);
        let quotes = quoting(&talk, by, notice);
        let (cx, view) = drawn_with_embeds_on(talk, quotes);
        view.read(|chat| {
            let card = chat.message_card(&link).expect("a message link's card");
            assert_eq!(card.title.as_deref(), Some(titled));
            assert_eq!(card.caption.as_deref(), captioned);
        });
        assert!(cx.has_text(titled), "{:?}", cx.texts());
    }
}

#[test]
fn a_card_waits_for_who_wrote_its_message() {
    let link = pages_link(&["7", "9", "2"]);
    let notice = Notice {
        subject: "Moved".into(),
        detail: "to Friday".into(),
        ..activity(&link)
    };
    let talk = with_a_row_linking(&link);
    let quotes = quoting(&talk, TASKS_ACCOUNT, notice);
    let (cx, view) = drawn_with_embeds_on(talk, |cx| {
        quotes(cx);
        cx.host()
            .handle_or_hold::<Ask<Identity>>(|query| match &query {
                identity::Query::Who { are }
                    if are.contains(&identity::Reference::Account(TASKS_ACCOUNT)) =>
                {
                    None
                }
                _ => Some(in_the_roster(&who_is_here(), query)),
            });
    });
    view.read(|chat| {
        let card = chat.message_card(&link).expect("a message link's card");
        assert_eq!(card.title, None);
    });
    assert!(!cx.has_text("Moved — to Friday"), "{:?}", cx.texts());
}

#[test]
fn a_message_link_whose_place_its_program_names_nothing_for_is_titled_all_the_same() {
    let link = comment_link("8");
    let (cx, view) = drawn_with_embeds(with_a_row_linking(&link));
    view.read(|chat| {
        let card = chat.message_card(&link).expect("a message link's card");
        assert!(card.title.is_some());
    });
    assert!(cx.has_text("ada: looks right"), "{:?}", cx.texts());
    assert!(cx.find("chat-message-m4-block-0-embed-0-naming").is_none());
}

const CARD: &str = "chat-message-m4-block-0-embed-0";

#[test]
fn a_message_card_unfolds_the_message_whole_and_says_it_once() {
    let link = pages_link(&["7", "9", "2"]);
    for touch in [false, true] {
        let (mut cx, _view) = drawn_with_embeds(with_a_row_linking(&link));
        cx.simulate_touch(touch);
        cx.run_until_parked();
        assert!(cx.has_text("ada: looks right"), "{:?}", cx.texts());
        cx.simulate_click(&format!("{CARD}-unfold"));
        cx.run_until_parked();
        let view::wire::Node::Embed {
            link: shown, flows, ..
        } = cx.node(CARD)
        else {
            panic!("the card frames what it links: {:?}", cx.texts());
        };
        assert_eq!((shown, *flows), (&link, true), "as tall as it is");
        let twice = cx.has_text("ada: looks right");
        assert!(!twice, "the message itself says who wrote it and what");
    }
}

#[test]
fn a_link_copied_from_a_message_is_its_card_alone_even_where_it_was_left_open() {
    let link = comment_link("9");
    let (mut cx, view) = drawn_with_embeds(with_a_row_linking(&link));
    let is_the_card_alone = |cx: &TestAppContext| {
        assert!(cx.has_text("ada: looks right"), "{:?}", cx.texts());
        assert!(
            cx.find(&format!("{CARD}-open")).is_some(),
            "a press opens it"
        );
        assert!(
            cx.find(&format!("{CARD}-unfold")).is_none(),
            "the app frames no conversation in a conversation, so there is nothing to unfold"
        );
        assert!(cx.find(CARD).is_none(), "nor is anything framed");
    };
    is_the_card_alone(&cx);
    cx.update(&view, |chat, _, cx| {
        chat.toggle_card(CARD, &link, cx);
    });
    cx.run_until_parked();
    is_the_card_alone(&cx);
}

fn is_on_its_way(cx: &TestAppContext) -> bool {
    let arrow = cx.node(&format!("{CARD}-unfold"));
    arrow.interactivity().expect("a button").aria.busy
}

#[test]
fn a_card_unfolds_once_it_is_known_whether_a_message_is_linked() {
    for (tail, names_one) in [(&["7", "9", "2"][..], true), (&["7", "9"], false)] {
        let link = pages_link(tail);
        let talk = with_a_row_linking(&link);
        let (answering, is_known) = (talk.clone(), Rc::new(std::cell::Cell::new(false)));
        let answers = is_known.clone();
        let (mut cx, view) = drawn_with_embeds_on(talk, |cx| {
            cx.host()
                .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
                    let asks = matches!(query, conversations::Query::LinkedAt { .. });
                    let answered = !asks || answers.get();
                    answered.then(|| Ok(answering.answer(query)))
                });
        });
        let naming = format!("{CARD}-naming");
        assert!(cx.find(&naming).is_some(), "{:?}", cx.texts());
        cx.simulate_click(&format!("{CARD}-unfold"));
        cx.run_until_parked();
        assert!(cx.find(CARD).is_none(), "nor is anything framed");
        assert!(is_on_its_way(&cx), "the arrow answers the press");
        is_known.set(true);
        cx.host()
            .answer_held::<Ask<::conversations::Conversations>>();
        cx.run_until_parked();
        assert!(cx.find(&naming).is_none(), "{:?}", cx.texts());
        assert!(cx.find(CARD).is_some(), "it is as its reader left it");
        assert!(is_on_its_way(&cx), "until that frame opens");
        view.read(|chat| assert_eq!(chat.message_card(&link).is_some(), names_one));
    }
}

const REMARKED: &str = "chat-message-m4-block-0-remark-place";

#[test]
fn an_activity_notice_with_no_subject_quotes_its_block_over_the_comment() {
    let link = comment_link("9");
    let notice = [Block::Notice(activity(&link))];
    let chain = session().chain_id;
    let pieces = crate::markup::pieces(
        &notice,
        &Names::empty(),
        &chain,
        &crate::programs::Programs::default(),
        None,
        &|_| false,
        true,
        Default::default(),
        false,
    );
    assert!(matches!(
        &pieces[..],
        [(0, crate::markup::Piece::Remark(_))]
    ));
    let (mut cx, view) = drawn_with_embeds(with_an_activity_notice_linking(&link));
    assert!(cx.has_text("Ship the comment row"));
    assert!(cx.has_text("looks right"));
    view.read(|chat| {
        assert_eq!(chat.links_shown().messages.len(), 1);
        let remark = chat.remark(&link).expect("a remark");
        assert_eq!(remark.place, Some("Ship the comment row"));
        assert!(
            remark.said.is_some(),
            "the comment is read through the link"
        );
    });
    cx.simulate_click(REMARKED);
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Beside), [link]);
}

#[test]
fn the_quote_draws_where_the_host_draws_no_embeds() {
    let link = comment_link("9");
    let (cx, _view, _) = open_on(with_an_activity_notice_linking(&link), |_| {});
    assert!(cx.has_text("Ship the comment row"));
    assert!(cx.has_text("looks right"));
}

#[test]
fn a_phone_draws_the_same_quote() {
    let link = comment_link("9");
    let (mut cx, _view, _) = open_on(with_an_activity_notice_linking(&link), |_| {});
    cx.simulate_touch(true);
    cx.simulate_resize(390., 640.);
    cx.run_until_parked();
    assert!(cx.has_text("Ship the comment row"));
    assert!(cx.has_text("looks right"));
}

#[test]
fn a_comment_whose_block_is_gone_stands_alone_and_says_no_address() {
    let link = comment_link("8");
    let (cx, _view, _) = open_on(with_an_activity_notice_linking(&link), |_| {});
    assert!(cx.has_text("looks right"), "{:?}", cx.texts());
    assert!(cx.find(REMARKED).is_none(), "{:?}", cx.texts());
    assert!(!cx.has_text(&link), "{:?}", cx.texts());
}

#[test]
fn a_comment_that_cannot_be_read_at_a_block_that_is_gone_shows_its_link() {
    let link = comment_link("8");
    let talk = with_an_activity_notice_linking(&link);
    let answering = talk.clone();
    let refused = |cx: &mut TestAppContext| super::quotes::with_quotes_unread(&answering, cx);
    let (mut cx, _view, _) = open_on(talk, refused);
    assert!(cx.has_text(&link), "{:?}", cx.texts());
    cx.simulate_click(REMARKED);
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Beside), [link]);
}

#[test]
fn a_quoted_block_shows_no_address_while_its_name_is_on_its_way() {
    let link = comment_link("9");
    let talk = with_an_activity_notice_linking(&link);
    let answering = talk.clone();
    let is_named = Rc::new(std::cell::Cell::new(false));
    let named = is_named.clone();
    let holding = move |cx: &mut TestAppContext| {
        cx.host()
            .handle_or_hold::<Ask<::conversations::Conversations>>(move |query| match query {
                conversations::Query::PlaceLabel { .. } if !named.get() => None,
                query => Some(Ok(answering.answer(query))),
            });
    };
    let (mut cx, _view, _) = open_on(talk, holding);
    assert!(cx.has_text("looks right"), "{:?}", cx.texts());
    assert!(cx.find(REMARKED).is_some(), "its line is kept for it");
    assert!(!cx.has_text(&link), "{:?}", cx.texts());
    is_named.set(true);
    cx.host()
        .answer_held::<Ask<::conversations::Conversations>>();
    cx.run_until_parked();
    assert!(cx.has_text("Ship the comment row"), "{:?}", cx.texts());
}

#[test]
fn a_notice_with_no_subject_reads_as_its_link_on_this_chain() {
    let link = comment_link("9");
    let spans = crate::message::notice_spans(&activity(&link), &session().chain_id);
    assert_eq!(spans[0].text, link);
    assert_eq!(spans[0].marks, vec![Mark::Link(link.clone())]);
}

#[test]
fn a_linked_block_named_anew_shows_its_new_name() {
    let talk = with_a_row_linking(&comment_link("9"));
    let answering = talk.clone();
    let (mut cx, _) = drawn_with_embeds(talk);
    assert!(cx.has_text("Ship the comment row"));
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| match query {
            conversations::Query::PlaceLabel { at } => {
                Ok(conversations::Reply::Label(place_label(&at).map(|label| {
                    conversations::Label {
                        title: "Ship the reply row".into(),
                        ..label
                    }
                })))
            }
            query => Ok(answering.answer(query)),
        });
    moved(&mut cx);
    assert!(cx.has_text("Ship the reply row"), "{:?}", cx.texts());
}

#[test]
fn names_that_come_back_the_same_redraw_nothing() {
    let (mut cx, _view, _) = open_on(with_an_activity_notice_linking(&comment_link("9")), |_| {});
    assert!(cx.has_text("Ship the comment row"));
    let drawn = cx.renders();
    moved(&mut cx);
    assert_eq!(cx.renders(), drawn);
}
