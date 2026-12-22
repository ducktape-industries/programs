//! What moves the view: the open conversation's own rows and no other's, one account where one
//! was written, and nothing at all when a link that dropped comes back for the same reader.
use super::*;
use conversations::tables::{HEADS, MESSAGES, ROOTS};
use view::methods::{Change, Changes};

type Talks = ::conversations::Conversations;

fn asked(cx: &TestAppContext) -> usize {
    cx.host().requests::<Ask<Talks>>().len() + cx.host().requests::<Ask<Identity>>().len()
}

fn a_post_lands_in(cx: &mut TestAppContext, room: &Address, seq: u64) {
    let room = room.root_key();
    let keys = vec![
        MESSAGES.key(&(room.clone(), seq)),
        ROOTS.key(&(room.clone(), seq)),
        HEADS.key(&room),
    ];
    let change = Change { height: 9, keys };
    cx.host().stream::<Changes<Talks>>().send(Some(change));
    cx.run_until_parked();
}

fn accounts_listed(cx: &TestAppContext) -> usize {
    (cx.host().requests::<Ask<Identity>>().iter())
        .filter(|query| matches!(query, identity::Query::List { .. }))
        .count()
}

#[test]
fn a_post_in_another_conversation_reads_nothing_here() {
    let (mut cx, _view, talk) = opened();
    let before = asked(&cx);
    let elsewhere = Address::of(::chat::room("general"));
    a_post_lands_in(&mut cx, &elsewhere, 4);
    assert_eq!(asked(&cx), before);
    talk.rows.borrow_mut().push(row(4, 8, "a fourth"));
    a_post_lands_in(&mut cx, &at(), 4);
    assert!(cx.has_text("a fourth"), "{:?}", cx.texts());
}

#[test]
fn a_link_that_dropped_and_came_back_keeps_the_conversation_and_reads_nothing() {
    let (mut cx, _view, _) = opened();
    let before = asked(&cx);
    for connected in [false, true] {
        cx.host().stream::<HostSession>().send(Session {
            connected,
            endpoint: "another address of the node".into(),
            ..session()
        });
        cx.run_until_parked();
        assert!(cx.has_text("a third"), "{:?}", cx.texts());
    }
    assert_eq!(asked(&cx), before);
}

#[test]
fn everyone_is_read_once_and_an_account_a_block_wrote_alone() {
    let (mut cx, _view, _) = opened();
    assert!(cx.has_text("ada"), "{:?}", cx.texts());
    assert_eq!(accounts_listed(&cx), 1);
    cx.host().handle::<Ask<Identity>>(|query| match query {
        identity::Query::Get { number: 8 } => {
            Ok(identity::Reply::Account(Some(person(8, "ada lovelace"))))
        }
        query => panic!("unexpected identity query: {query:?}"),
    });
    let keys = vec![identity::tables::ACCOUNTS.key(&8u64)];
    let change = Change { height: 9, keys };
    cx.host().stream::<Changes<Identity>>().send(Some(change));
    cx.run_until_parked();
    assert!(cx.has_text("ada lovelace"), "{:?}", cx.texts());
    assert_eq!(accounts_listed(&cx), 1);
}
