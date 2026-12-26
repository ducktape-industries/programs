//! What push answers its sender of a notice, beside a program at the notifications role that lets
//! push read it, and one that does not.
use abi::BlobId;
use abi::open::{Later, Open};
use identity_contract as identity;
use notifications_contract as notices;
use program::unauthorized;

use super::*;

const NOTICES: &str = "notices";
const OLDER: &str = "older-notices";
const PUSH: &str = "renamed";

struct Notices;

impl Program for Notices {
    const NAME: &'static str = NOTICES;
    type Op = ();
    type Query = notices::Query;
    type Reply = notices::Reply;

    fn query(ctx: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        assert_eq!(ctx.env().origin, Origin::Program(PUSH.into()));
        let notices::Query::Told { seq } = query else {
            panic!("{query:?}")
        };
        if ctx.env().program == OLDER {
            return Err(unauthorized("its recipient alone"));
        }
        Ok(notices::Reply::Told(
            (seq < 9).then(|| Open::from(answered(seq))),
        ))
    }
}

struct Accounts;

impl Program for Accounts {
    const NAME: &'static str = "identity";
    type Op = ();
    type Query = identity::Query;
    type Reply = identity::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let identity::Query::Get { number } = query else {
            panic!("{query:?}")
        };
        assert_eq!(number, GUEST);
        Ok(identity::Reply::Account(Some(identity::Account {
            number,
            card: identity::Card {
                name: "ada".into(),
                avatar: Some(BlobId::Sha256([4; 32])),
                bio: None,
                updated_at: 0,
            },
            control: identity::Control::User { keys: Vec::new() },
        })))
    }
}

/// Change 1 stands, 2 was taken back and 3 is words alone.
fn answered(seq: u64) -> notices::Told {
    let change = notices::Change {
        seq,
        source: notices::Source {
            program: "org/talk".into(),
            object: notices::Object::new("message", "design-7").unwrap(),
        },
        revision: 1,
        recipient: OWNER,
        reason: notices::Reason::Mention,
        kind: notices::Kind::Added,
        detail: Vec::new(),
        actor: notices::Actor::Account(GUEST),
        cause: Cause::Direct,
        height: 1,
    };
    let said = notices::Said {
        by: Some(GUEST),
        room: None,
        text: "is this ready?".into(),
        picture: None,
        answer: None,
        sealed: Later(None),
    };
    notices::Told {
        notice: Open::from(notices::Notice {
            change,
            strength: notices::Strength::Alert,
        }),
        stands: seq != 2,
        ends: None,
        words: Some(Open::from(notices::Words {
            title: "#design".into(),
            body: "ada: is this ready?".into(),
            link: None,
            filed: None,
            leave: None,
            waits: false,
        })),
        said: Later((seq != 3).then(|| ("org/talk".into(), Open::from(said)))),
    }
}

fn chain(record: &str) -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles_with(notices::ROLE, record));
    let push = chain.seat_awaiting::<Push>(PUSH);
    chain.seat::<Notices>(NOTICES);
    chain.seat::<Notices>(OLDER);
    chain.seat::<Accounts>(Accounts::NAME);
    ROUTED.put(
        &push.exec(env()),
        &Routed {
            link: None,
            key: KEY,
            relay: relay(),
        },
    );
    chain
}

fn asked(chain: &MockChain, origin: Origin, change: u64) -> Result<Option<Says>, Error> {
    let answer = chain.query_as(origin, PUSH, &Query::Says { change })?;
    let Reply::Says(says) = answer else {
        panic!("{answer:?}")
    };
    Ok(says.map(|says| says.read().unwrap()))
}

#[test]
fn the_sender_alone_is_told_what_a_notice_says_and_who_said_it() {
    let chain = chain(NOTICES);
    let sender = || Origin::Signed(KEY.to_vec());
    let expected = Says {
        by: Some(SaidBy {
            name: "ada".into(),
            face: Some(BlobId::Sha256([4; 32])),
            agent: false,
        }),
        ..Says::of(answered(1)).unwrap()
    };
    assert_eq!(asked(&chain, sender(), 1).unwrap(), Some(expected));
    let words_alone = Says::of(answered(3)).unwrap();
    assert_eq!(asked(&chain, sender(), 3).unwrap(), Some(words_alone));
    for gone in [2, 9] {
        assert_eq!(asked(&chain, sender(), gone).unwrap(), None);
    }
    for other in [
        Origin::Signed(vec![7; 32]),
        Origin::Program("org/talk".into()),
    ] {
        let refused = asked(&chain, other, 1).unwrap_err();
        assert_eq!(refused.code, program::code::UNAUTHORIZED);
    }
}

#[test]
fn a_role_that_does_not_let_push_read_a_notice_is_said_so() {
    let refused = asked(&chain(OLDER), Origin::Signed(KEY.to_vec()), 1).unwrap_err();
    assert_eq!(refused.code, program::code::UNAUTHORIZED);
}
