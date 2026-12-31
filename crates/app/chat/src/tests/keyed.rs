//! The key of a direct room of one person and one agent: which rooms have one, and who alone opens it.
use ::program::{ExecCtx, ProgramId, Sibling};
use encryption_role::{CopyState, Opener, ROLE};
use store::PageRows;

use super::channels::open_dm;
use super::*;
use crate::dm_channel_id;

const KEEPS_KEYS: &str = "acme/keys";

/// Chat beside the program that keeps keys, which says that `opener` opens whatever it is asked about.
fn keeping(opener: Option<u64>) -> Chat {
    let chat = Chat::default();
    let answer: Sibling = Box::new(move |_, asked| {
        let encryption_role::Query::Openers { .. } = abi::decode(asked).unwrap() else {
            panic!("only who opens a room is asked");
        };
        let open = opener.map(|account| PageRows {
            items: vec![Opener {
                account,
                state: CopyState::Opens,
            }],
            next: None,
        });
        Ok(abi::encode(&encryption_role::Reply::Openers(open)))
    });
    let mut store = chat.store.borrow_mut();
    store.siblings.insert(KEEPS_KEYS.into(), answer);
    drop(store);
    chat
}

fn keyed_by(chat: &mut Chat, who: &Principal) -> ExecCtx {
    chat.height += 1;
    let env = chat.env(signer(who), Some(who.clone()));
    let roles = MockHost::roles_and(env.roles.clone(), ROLE, KEEPS_KEYS);
    chat.store.exec(Env { roles, ..env })
}

/// What the program that keeps keys is sent since it was last asked for.
fn asked_for(chat: &Chat) -> Vec<encryption_role::Op> {
    let to = ProgramId::from(KEEPS_KEYS);
    let sent = chat.store.take_emitted().into_iter();
    sent.filter(|emitted| emitted.message.target == to)
        .map(|emitted| abi::decode(&emitted.message.payload).unwrap())
        .collect()
}

fn a_key_for(person: u64, room: String) -> encryption_role::Op {
    encryption_role::Op::Create {
        kind: crate::discussed::ROOM.into(),
        id: room,
        openers: vec![person],
    }
}

#[test]
fn the_person_alone_opens_the_key_of_a_room_with_an_agent_whoever_opens_the_room() {
    for (who, counterpart) in [(ADA, AGENT), (Principal::Account(AGENT), 1)] {
        let mut chat = keeping(None);
        let ctx = keyed_by(&mut chat, &who);
        crate::Chat::execute(&ctx, open_dm(counterpart)).unwrap();
        assert_eq!(asked_for(&chat), [a_key_for(1, dm_channel_id(1, AGENT))]);
    }
}

#[test]
fn a_room_from_before_there_were_keys_gets_its_own_as_it_is_opened_again_and_no_second() {
    let mut chat = keeping(None);
    chat.ok(&ADA, open_dm(AGENT));
    assert_eq!(asked_for(&chat), [], "no program keeps keys here");
    let ctx = keyed_by(&mut chat, &ADA);
    crate::Chat::execute(&ctx, open_dm(AGENT)).unwrap();
    assert_eq!(asked_for(&chat), [a_key_for(1, dm_channel_id(1, AGENT))]);

    let mut chat = keeping(Some(1));
    for _ in 0..2 {
        let ctx = keyed_by(&mut chat, &ADA);
        crate::Chat::execute(&ctx, open_dm(AGENT)).unwrap();
        assert_eq!(asked_for(&chat), []);
    }
}

#[test]
fn a_room_of_two_people_has_no_key_of_this_kind() {
    let mut chat = keeping(None);
    let ctx = keyed_by(&mut chat, &ADA);
    crate::Chat::execute(&ctx, open_dm(2)).unwrap();
    assert_eq!(asked_for(&chat), []);
}
