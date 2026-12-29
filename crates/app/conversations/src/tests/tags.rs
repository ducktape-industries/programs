//! Every Op, Query and Reply variant keeps the tag it was given: tags rise in the order variants are
//! declared, a retired variant's tag stays taken (a gap), and a tag past the last one decodes as nothing.
use borsh::schema::Definition;

use super::*;

fn tags_of(declaration: &str) -> Vec<i64> {
    let schema = ::program::schema::interface::<crate::Conversations>();
    let Some(Definition::Enum { variants, .. }) = schema.get_definition(declaration) else {
        panic!("{declaration} is an enum in the program's schema");
    };
    variants.iter().map(|(tag, _, _)| *tag).collect()
}

/// Past the last tag of its own: the highest one there is says that a call goes by a trait.
fn past_the_last(declaration: &str) -> u8 {
    let is_its_own = |tag: &i64| *tag != i64::from(u8::MAX);
    let last = tags_of(declaration).into_iter().filter(is_its_own).max();
    u8::try_from(last.expect("a variant") + 1).expect("a tag fits a byte")
}

#[test]
fn each_op_query_and_reply_tag_rises_in_declaration_order_from_zero() {
    for declaration in ["Op", "Query", "Reply"] {
        let tags = tags_of(declaration);
        assert_eq!(tags.first(), Some(&0), "{declaration}");
        assert!(
            tags.windows(2).all(|pair| pair[0] < pair[1]),
            "{declaration}: {tags:?}"
        );
    }
}

#[test]
fn a_tag_past_the_last_variant_writes_nothing_and_asks_nothing() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let before = talk.store.borrow().state.clone();
    let past = past_the_last("Op");
    let ctx = talk.next(&BO);
    let refused = talk
        .store
        .attempt(|| ::program::execute::<crate::Conversations>(&ctx, &[past]))
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(talk.store.borrow().state, before);
    let asked = past_the_last("Query");
    assert!(::program::query::<crate::Conversations>(&talk.reads(), &[asked]).is_err());
}

#[test]
fn a_retired_querys_tag_asks_nothing() {
    let talk = Talk::with_room(Posting::Anyone);
    let tags = tags_of("Query");
    for retired in 15u8..=18 {
        assert!(!tags.contains(&i64::from(retired)));
        assert!(::program::query::<crate::Conversations>(&talk.reads(), &[retired]).is_err());
    }
}
