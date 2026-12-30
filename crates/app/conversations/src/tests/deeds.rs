//! What an op of conversations' own does, as whoever carries it for somebody is told (the trait `deeds`),
//! and how one asked by the trait `messaging` reads in conversations' own words.
use ::program::within::Sealed;
use deeds_trait::{Deed, Deeds};
use messaging_trait::{Op as Asked, Post, Said};

use super::*;
use crate::Conversations;

fn does(chat: &Talk, op: Op) -> Vec<Deed> {
    Conversations::deeds(&chat.reads(), abi::encode(&op)).unwrap()
}

#[test]
fn an_op_that_writes_says_where_and_by_which_id_and_with_which_links() {
    let mut chat = Talk::with_room(Posting::Anyone);
    let link = "duck://net-00000000/forge/programs/change/7";
    let says = Deed::Says {
        at: at(GENERAL, None),
        message_id: "m1".into(),
        links: vec![link.into()],
    };
    let text = format!("see {link}");
    assert_eq!(does(&chat, post(GENERAL, "m1", &text, None)), [says]);
    chat.post(&BO, "m1", "ship it", None);
    chat.post(&BO, "m2", "now", Some(1));
    for op in [edit(2, "later"), delete(2), delete(1)] {
        let thread = at(GENERAL, Some(1));
        assert_eq!(does(&chat, op), [Deed::Rewords { thread }]);
    }
    let there = Deed::Touches {
        at: at(GENERAL, None),
    };
    assert_eq!(does(&chat, react(2, "👍", true)), [there]);
}

#[test]
fn an_op_that_chooses_what_one_hears_sets_it_for_its_sender_and_says_what_is_heard_now() {
    let chat = Talk::with_room(Posting::Anyone);
    let listen = |listening| Op::Listen {
        resource: room(GENERAL),
        listening,
    };
    let there = at(GENERAL, None);
    let mut chosen = vec![
        Deed::Touches { at: there.clone() },
        Deed::Sets {
            what: "what an account hears".into(),
        },
    ];
    assert_eq!(does(&chat, listen(false)), chosen);
    chosen.push(Deed::Listens { at: there });
    assert_eq!(does(&chat, listen(true)), chosen);
}

#[test]
fn bytes_that_are_no_op_do_nothing() {
    let chat = Talk::with_room(Posting::Anyone);
    let nothing = Conversations::deeds(&chat.reads(), vec![255, 255]).unwrap();
    assert!(nothing.is_empty());
}

#[test]
fn a_post_asked_by_the_trait_is_written_out_as_the_op_of_its_own_that_does_the_same() {
    let chat = Talk::with_room(Posting::Anyone);
    let own = |asked: &Asked| {
        let sealed = Sealed::of::<Asked>(asked).bytes();
        let own = Conversations::in_its_own(&chat.reads(), sealed).unwrap();
        own.map(|own| abi::decode::<Op>(&own).unwrap())
    };
    let asked = Asked::Post(Post {
        at: at(GENERAL, None),
        message_id: "m1".into(),
        said: Said::typed("doors open"),
        author: None,
    });
    assert_eq!(own(&asked), Some(post(GENERAL, "m1", "doors open", None)));
    assert_eq!(own(&Asked::KeepsLinks { keeps: true }), None);
}
