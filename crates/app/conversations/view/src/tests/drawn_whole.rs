//! A message drawn whole in another, a comment under the line of its page that tells of it or a
//! message quoted, has its files read and its links named as one with a row of its own does, and is
//! drawn again as they come. So has a message a tag picks that no window of the room holds.
use super::attachments::{files_host, picture_at};
use super::cards::with_an_activity_notice_linking;
use super::linked::{Works, task};
use super::*;
use crate::quoting::Quoting;
use conversations::frame::Given;
use conversations::{Block, Mark, Query, Reply, Span};
use view::wire::Node;

const ROW: &str = "chat-message-m4-row";

fn picture() -> conversations::message::Attachment {
    picture_at("/chat/general/m5/tape.png".into())
}

fn paragraph(text: &str, mark: Option<Mark>) -> Block {
    Block::Paragraph(vec![Span {
        text: text.into(),
        marks: mark.into_iter().collect(),
    }])
}

fn with_a_picture_and_a_link(seq: u64) -> MsgRow {
    let link = task(41);
    MsgRow {
        blocks: vec![
            paragraph("what it looks like", None),
            Block::Attachment(picture()),
            paragraph(&link, Some(Mark::Link(link.clone()))),
        ],
        ..row(seq, 8, "what it looks like")
    }
}

fn comment(seq: u64) -> String {
    let at = Address::at(a_page(), vec![conversations::Part::new("block", "9")]);
    links::conversation_link(&session().chain_id, &at, Some(seq)).expect("a link")
}

fn saying(seq: u64, blocks: Vec<Block>) -> MsgRow {
    MsgRow {
        blocks,
        ..row(seq, 8, "")
    }
}

fn drawn(talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    (talk.elsewhere.borrow_mut()).push(with_a_picture_and_a_link(5));
    let (mut cx, view, _) = open_on(talk, |cx| {
        Works::default().serve(cx);
        files_host(cx);
    });
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

fn pictures(node: &Node) -> usize {
    let own = matches!(node, Node::Image { .. });
    usize::from(own) + node.children().iter().map(pictures).sum::<usize>()
}

fn shows_it_whole(cx: &mut TestAppContext, view: &Entity<Conversation>) {
    for touch in [false, true] {
        cx.simulate_touch(touch);
        cx.run_until_parked();
        let is_read = |chat: &Conversation| chat.files().picture(&picture()).is_some();
        assert!(view.read(is_read), "{touch}: its picture is read");
        assert_eq!(pictures(cx.node(ROW)), 1, "{touch}: and drawn");
        assert!(cx.has_text("Task 41"), "{touch}: {:?}", cx.texts());
    }
}

#[test]
fn a_comment_under_the_line_that_tells_of_it_shows_its_picture_and_what_its_link_names() {
    let (mut cx, view) = drawn(with_an_activity_notice_linking(&comment(5)));
    shows_it_whole(&mut cx, &view);
}

#[test]
fn a_message_quoted_shows_its_picture_and_what_its_link_names() {
    let talk = Talk::new();
    (talk.rows.borrow_mut()).push(saying(4, Quoting::Whole(comment(5)).blocks()));
    let (mut cx, view) = drawn(talk);
    shows_it_whole(&mut cx, &view);
}

#[test]
fn a_message_quoted_in_a_fold_shows_its_picture_and_what_its_link_names() {
    let talk = Talk::new();
    let folding = Block::Details {
        summary: Vec::new(),
        blocks: Quoting::Whole(comment(5)).blocks(),
    };
    talk.rows.borrow_mut().push(saying(4, vec![folding]));
    let (mut cx, view) = drawn(talk);
    cx.simulate_click("chat-message-m4-block-0-summary");
    cx.run_until_parked();
    shows_it_whole(&mut cx, &view);
}

#[test]
fn a_quote_of_the_line_that_tells_of_a_comment_shows_what_the_comment_does() {
    let telling = with_an_activity_notice_linking(&comment(5));
    let told = telling.rows.borrow_mut().pop().expect("the line");
    let talk = Talk::new();
    let telling = MsgRow {
        seq: 6,
        message_id: "m6".into(),
        ..told
    };
    talk.elsewhere.borrow_mut().push(telling);
    (talk.rows.borrow_mut()).push(saying(4, Quoting::Whole(comment(6)).blocks()));
    let (mut cx, view) = drawn(talk);
    shows_it_whole(&mut cx, &view);
}

#[test]
fn words_chosen_out_of_a_message_read_none_of_its_files() {
    let talk = Talk::new();
    let part = Quoting::Part {
        link: comment(5),
        words: "what it looks like".into(),
    };
    talk.rows.borrow_mut().push(saying(4, part.blocks()));
    let (cx, view) = drawn(talk);
    assert!(cx.has_text("what it looks like"), "{:?}", cx.texts());
    view.read(|chat| {
        let files = chat.files();
        assert!(files.shown(&picture()).is_none() && files.unread(&picture()).is_none());
    });
}

#[test]
fn a_message_a_tag_picks_shows_the_picture_it_carries() {
    let talk = Talk::new();
    let answering = talk.clone();
    let (mut cx, view) = drawn(talk);
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| match query {
            Query::TagSearch { .. } => Ok(Reply::TagHits(page(vec![with_a_picture_and_a_link(4)]))),
            query => Ok(answering.answer(query)),
        });
    let given = Given {
        tag: Some("bug".into()),
        ..Given::default()
    };
    super::full_width::framed(&mut cx, &given);
    shows_it_whole(&mut cx, &view);
}
