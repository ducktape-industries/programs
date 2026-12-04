//! A bare link to a message at a page's block, or a notice with no subject linking it, draws as
//! the link card: the block's name over the message as it reads now, opening the page at the
//! block; a place its program names nothing for keeps the card as any link's.
use super::*;
use conversations::message::Status;
use conversations::{Block, Mark, Notice, Part, Span};

fn block(id: &str) -> Address {
    Address::at(a_page(), vec![Part::new("block", id)])
}

fn comment_link(block_id: &str) -> String {
    links::conversation_link(&session().chain_id, &block(block_id), Some(2)).expect("a link")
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

fn activity(link: &str) -> Notice {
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

fn with_an_activity_notice_linking(link: &str) -> Talk {
    let talk = Talk::new();
    let noticing = MsgRow {
        blocks: vec![Block::Notice(activity(link))],
        ..row(4, 8, "")
    };
    talk.rows.borrow_mut().push(noticing);
    talk
}

fn drawn_with_embeds(talk: Talk) -> (TestAppContext, Entity<Conversation>) {
    let (mut cx, view, _) = open_on(talk, |_| {});
    cx.update(&view, |chat, _, cx| {
        chat.host_draws_embeds = true;
        cx.notify();
    });
    cx.run_until_parked();
    (cx, view)
}

#[test]
fn a_comment_link_draws_its_block_over_the_comment_and_opens_the_page_at_the_block() {
    let link = comment_link("9");
    let (cx, view) = drawn_with_embeds(with_a_row_linking(&link));
    assert!(cx.has_text("Ship the comment row"));
    assert!(cx.has_text("ada: looks right"));
    let the_block = ducklink::mint(
        &session().chain_id,
        "ducktape-industries/pages",
        &["7", "9"],
    );
    view.read(|chat| {
        let card = chat.message_card(&link).expect("a message link's card");
        assert_eq!(card.title.as_deref(), Some("Ship the comment row"));
        assert_eq!(card.caption.as_deref(), Some("ada: looks right"));
        assert_eq!(card.opens, the_block);
    });
}

#[test]
fn a_message_link_whose_place_its_program_names_nothing_for_opens_itself() {
    let link = comment_link("8");
    let (_cx, view) = drawn_with_embeds(with_a_row_linking(&link));
    view.read(|chat| {
        let card = chat.message_card(&link).expect("a message link's card");
        assert_eq!(card.title, None);
        assert_eq!(card.opens, None);
        assert_eq!(card.caption.as_deref(), Some("ada: looks right"));
    });
}

#[test]
fn an_activity_notice_with_no_subject_draws_as_its_message_links_card() {
    let link = comment_link("9");
    let (cx, view) = drawn_with_embeds(with_an_activity_notice_linking(&link));
    assert!(cx.has_text("Ship the comment row"));
    assert!(cx.has_text("ada: looks right"));
    view.read(|chat| assert_eq!(chat.embedded_messages().len(), 1));
}

#[test]
fn a_notice_with_no_subject_reads_as_its_link_on_this_chain() {
    let link = comment_link("9");
    let spans = crate::message::notice_spans(&activity(&link), &session().chain_id);
    assert_eq!(spans[0].text, link);
    assert_eq!(spans[0].marks, vec![Mark::Link(link.clone())]);
}
