//! Every Op, Query and Reply variant is numbered in the order it is declared, from 0 with no gap,
//! so a variant only ever joins at the end; a tag past the last one decodes as nothing.
use borsh::schema::Definition;

use super::*;

fn tags_of(declaration: &str) -> Vec<i64> {
    let schema = ::program::schema::interface::<crate::Conversations>();
    let Some(Definition::Enum { variants, .. }) = schema.get_definition(declaration) else {
        panic!("{declaration} is an enum in the program's schema");
    };
    variants.iter().map(|(tag, _, _)| *tag).collect()
}

#[test]
fn each_op_query_and_reply_is_numbered_in_order_from_zero() {
    for declaration in ["Op", "Query", "Reply"] {
        let tags = tags_of(declaration);
        let counted: Vec<i64> = (0..tags.len() as i64).collect();
        assert_eq!(tags, counted, "{declaration}");
    }
}

#[test]
fn a_tag_past_the_last_variant_writes_nothing_and_asks_nothing() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let before = talk.store.borrow().state.clone();
    let past = tags_of("Op").len() as u8;
    let ctx = talk.next(&BO);
    let refused = talk
        .store
        .attempt(|| ::program::execute::<crate::Conversations>(&ctx, &[past]))
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(talk.store.borrow().state, before);
    let asked = tags_of("Query").len() as u8;
    assert!(::program::query::<crate::Conversations>(&talk.reads(), &[asked]).is_err());
}
