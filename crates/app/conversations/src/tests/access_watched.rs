//! That a resource's own program took an account off it, or retold its access, is announced at the
//! resource with the account that may have lost its place, sealed or not; one's own unfollow is not.
use super::*;
use crate::AccessChanged;

fn told(chat: &Talk) -> Vec<AccessChanged> {
    let announced = announced(&chat.store, crate::ACCESS_KIND).into_iter();
    let told = announced.map(|said| {
        assert_eq!(said.addresses, [at_general()]);
        assert_eq!(said.by, None);
        assert!(!said.settles && !said.asks && !said.closed);
        borsh::from_slice(&said.event).expect("the change is its event")
    });
    told.collect()
}

fn at_general() -> String {
    let tail = crate::link::path(&crate::Address::of(room(GENERAL)), None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(crate::PROGRAM, &tail).unwrap()
}

fn unfollow(account: u64) -> Op {
    Op::Follow {
        resource: room(GENERAL),
        account,
        following: false,
    }
}

fn changed(account: Option<u64>) -> AccessChanged {
    AccessChanged {
        resource: room(GENERAL),
        account,
    }
}

#[test]
fn whom_a_resource_let_go_and_that_its_access_was_retold_are_announced_there() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.announcing = true;
    let bo = BO.account().expect("bo is an account");
    chat.ok(&BO, unfollow(bo));
    assert!(told(&chat).is_empty(), "their own unfollow");
    chat.ok(&ROOM_PROGRAM, unfollow(bo));
    assert_eq!(told(&chat), [changed(Some(bo))]);
    let retell = Op::Retell {
        kind: KIND.into(),
        id: GENERAL.into(),
    };
    chat.ok(&ROOM_PROGRAM, retell);
    assert_eq!(told(&chat), [changed(None)]);
}
