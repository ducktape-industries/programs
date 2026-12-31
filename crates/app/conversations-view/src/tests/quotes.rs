//! A composer says the message it quotes in the words that message is drawn in, from the first
//! frame, and calls it unavailable only once it was read and is not there.
use super::*;
use crate::composer::Target;
use crate::quoting::Quoting;
use conversations::message::Status;
use conversations::{Block, Notice, Query};
use view::host::Error;

const RUN: &str = "@ducktape-industries/pages/972194111223968611/run/1";

fn an_edit_told_of() -> MsgRow {
    let edited = Notice {
        kind: "activity".into(),
        group: "edit".into(),
        subject: "Edited".into(),
        link: Some(RUN.into()),
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    MsgRow {
        blocks: vec![Block::Notice(edited)],
        ..row(4, 8, "")
    }
}

pub(super) fn with_quotes_unread(talk: &Talk, cx: &mut TestAppContext) {
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| match query {
            Query::Quotes { .. } => Err(Error::new("unavailable", "no node answered")),
            query => Ok(answering.answer(query)),
        });
}

fn with_quotes_read(talk: &Talk, cx: &mut TestAppContext) {
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| Ok(answering.answer(query)));
    moved(cx);
}

#[test]
fn an_edit_told_of_is_quoted_by_its_words_at_once_and_not_by_its_address() {
    let talk = Talk::new();
    talk.rows.borrow_mut().push(an_edit_told_of());
    let (mut cx, view, talk) = open_on(talk, |_| {});
    with_quotes_unread(&talk, &mut cx);
    let asks = view::wire::Action::ShowContextMenu;
    cx.simulate_a11y_action("chat-message-m4", asks, None);
    cx.run_until_parked();
    cx.simulate_click("chat-menu-quote");
    cx.run_until_parked();
    assert!(cx.has_text("ada · Edited"), "{:?}", cx.texts());
    with_quotes_read(&talk, &mut cx);
    assert!(cx.has_text("ada · Edited"), "{:?}", cx.texts());
    view.read(|chat| {
        let messages = chat.messages(crate::Pane::Timeline);
        let told = messages.iter().find(|message| message.seq == 4);
        let told = told.expect("the edit's row");
        assert_eq!(chat.heard_of(told), "Edited");
        assert_eq!(chat.text_of(told), format!("Edited ({RUN})"));
    });
}

#[test]
fn a_quote_not_read_yet_is_not_called_unavailable_until_it_is_read_and_gone() {
    let (mut cx, view, talk) = opened();
    with_quotes_unread(&talk, &mut cx);
    let gone = links::message_link(&session().chain_id, &place(), 99);
    cx.update(&view, |chat, _, cx| {
        let target = Target::Post {
            channel: place(),
            thread: None,
        };
        chat.drafts.entry(&target.key(), cx).quote = gone.map(Quoting::Whole);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.has_text(&words::QUOTED), "{:?}", cx.texts());
    assert!(!cx.has_text(&words::QUOTED_IS_GONE), "{:?}", cx.texts());
    with_quotes_read(&talk, &mut cx);
    assert!(cx.has_text(&words::QUOTED_IS_GONE), "{:?}", cx.texts());
}
