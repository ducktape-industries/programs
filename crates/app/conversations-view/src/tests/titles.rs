//! A conversation's title follows the program that names it: a block of that program reads it
//! again and the pane and the window show the new one; a block of conversations that touches no
//! hook reads nothing again.
use super::*;
use view::methods::{Change, Changes, HostTitle};

pub(super) struct PagesProgram;
impl program::Program for PagesProgram {
    const NAME: &'static str = "ducktape-industries/pages";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
        unreachable!()
    }

    fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
        unreachable!()
    }
}

pub(super) fn the_pages_program_wrote(cx: &TestAppContext) {
    let change = Change {
        height: 9,
        keys: vec![b"page/7".to_vec()],
    };
    cx.host()
        .stream::<Changes<PagesProgram>>()
        .send(Some(change));
}

fn labels_asked(cx: &TestAppContext) -> usize {
    (cx.host()
        .requests::<Ask<::conversations::Conversations>>()
        .into_iter())
    .filter(|query| matches!(query, conversations::Query::Label { .. }))
    .count()
}

#[test]
fn a_block_of_the_program_that_names_the_conversation_shows_its_new_title() {
    let (mut cx, _view, talk) = opened();
    assert!(cx.has_text("Block of page 7"));
    let asked = labels_asked(&cx);
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| match query {
            conversations::Query::Label { resource } => {
                Ok(conversations::Reply::Label(Some(conversations::Label {
                    title: "Renamed page".into(),
                    path: vec![resource.id],
                })))
            }
            query => Ok(answering.answer(query)),
        });
    the_pages_program_wrote(&cx);
    cx.run_until_parked();
    assert_eq!(
        labels_asked(&cx),
        asked + 1,
        "its title is read again, once"
    );
    assert!(cx.has_text("Renamed page"), "{:?}", cx.texts());
    let titled = cx.host().requests::<HostTitle>();
    assert_eq!(titled.last().map(String::as_str), Some("Renamed page"));
}

#[test]
fn a_block_of_conversations_that_touches_no_hook_reads_no_title_again() {
    let (mut cx, _view, _) = opened();
    let asked = labels_asked(&cx);
    let change = Change {
        height: 9,
        keys: vec![b"unrelated".to_vec()],
    };
    (cx.host()
        .stream::<Changes<::conversations::Conversations>>())
    .send(Some(change));
    cx.run_until_parked();
    assert_eq!(labels_asked(&cx), asked);
}
