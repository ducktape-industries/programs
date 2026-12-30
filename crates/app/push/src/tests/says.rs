//! What push answers its sender of the notices, beside a program at the notifications role that keeps
//! them its own way and answers by the trait, and one that lets push read none.
use abi::BlobId;
use abi::open::{Later, Open};
use identity_role as identity;
use notifications_trait::{
    Carried, NAME, Notice, Notifications, Relation, Report, Strength, ToCarry, Told, ToldPage,
};
use notifier_trait::{
    Actor, Change, Kind, Object, PanelRow, PanelsFor, Reason, Said, Source, Words,
};
use program::within::Sealed;
use program::{ProgramId, unauthorized};
use store::{Item, PageRequest, PageRows};

use super::*;

const NOTICES: &str = "notices";
const CLOSED_TO_PUSH: &str = "closed-notices";
const PUSH: &str = "renamed";
const NEWEST: Item<u64> = Item::new("newest");

/// Tells three notices: 1 stands, 2 was taken back and 3 is words alone.
struct Notices;

impl Program for Notices {
    const NAME: &'static str = NOTICES;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Notices: notifications_trait, followed_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Notices {
    fn lets_in(ctx: &QueryCtx) -> Result<(), Error> {
        assert_eq!(ctx.env().origin, Origin::Program(PUSH.into()));
        match ctx.env().program == CLOSED_TO_PUSH {
            true => Err(unauthorized("its recipient alone")),
            false => Ok(()),
        }
    }
}

impl Notifications for Notices {
    fn report(_: &ExecCtx, _: Vec<Report>) -> Result<(), Error> {
        Ok(())
    }

    fn received(_: &ExecCtx, _: u64) -> Result<(), Error> {
        Ok(())
    }

    fn concerned(_: &QueryCtx, _: Object) -> Result<Vec<Relation>, Error> {
        Ok(Vec::new())
    }

    fn told(
        ctx: &QueryCtx,
        account: u64,
        after: Option<u64>,
        limit: Option<u64>,
    ) -> Result<ToldPage, Error> {
        Self::lets_in(ctx)?;
        assert_eq!((account, limit), (OWNER, Some(1)));
        let next = after.and_then(|after| after.checked_add(1));
        let next = next.filter(|next| *next <= 3);
        Ok(ToldPage {
            items: next
                .map(|next| Open::from(answered(next)))
                .into_iter()
                .collect(),
            received: Some(2),
            received_on: Some(vec![6; 32]),
            ..ToldPage::default()
        })
    }

    fn asks(_: &QueryCtx, _: PanelsFor) -> Result<Vec<(ProgramId, Open<PanelRow>)>, Error> {
        Ok(Vec::new())
    }

    fn reads(
        _: &QueryCtx,
        _: u64,
        _: u64,
        _: &PageRequest,
    ) -> Result<PageRows<notifications_trait::KeptRead>, Error> {
        Ok(PageRows {
            items: Vec::new(),
            next: None,
        })
    }

    fn to_carry(ctx: &QueryCtx, after: u64, limit: u64) -> Result<ToCarry, Error> {
        Self::lets_in(ctx)?;
        let newest = NEWEST.get(ctx)?.unwrap_or(3);
        let numbers = (after + 1..=newest).take(limit as usize);
        Ok(ToCarry {
            through: numbers.clone().last().unwrap_or(after),
            items: numbers.map(|number| Open::from(carried(number))).collect(),
            newest,
        })
    }
}

fn carried(number: u64) -> Carried {
    Carried {
        number,
        account: OWNER,
        strength: Strength::Alert,
        ends: None,
        actor: Actor::Account(GUEST),
        height: 1,
    }
}

struct Accounts;

impl Program for Accounts {
    const NAME: &'static str = "identity";
    type Op = ();
    type Query = identity::Query;
    type Reply = identity::Reply;

    fn query(_: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        let ada = identity::Profile {
            number: GUEST,
            name: "ada".into(),
            kind: identity::Kind::User,
        };
        let shown = identity::Known {
            avatar: Some(BlobId::Sha256([4; 32])),
            ..ada.into()
        };
        assert!(matches!(query, identity::Query::Who { .. }), "{query:?}");
        Ok(identity::mock::found(&[shown], &query).unwrap())
    }
}

fn answered(seq: u64) -> Told {
    let change = Change {
        seq,
        source: Source {
            program: "org/talk".into(),
            object: Object::new("message", "design-7").unwrap(),
        },
        revision: 1,
        recipient: OWNER,
        reason: Reason::Mention,
        kind: Kind::Added,
        detail: Vec::new(),
        actor: Actor::Account(GUEST),
        cause: Cause::Direct,
        height: 1,
    };
    let said = Said {
        by: Some(GUEST),
        room: None,
        text: "is this ready?".into(),
        picture: None,
        answer: None,
        sealed: Later(None),
    };
    Told {
        notice: Open::from(Notice {
            change,
            strength: Strength::Alert,
        }),
        stands: seq != 2,
        ends: None,
        words: Some(Open::from(Words {
            title: "#design".into(),
            body: "ada: is this ready?".into(),
            link: None,
            filed: None,
            leave: None,
            waits: false,
        })),
        said: Later((seq != 3).then(|| ("org/talk".into(), Open::from(said)))),
        thread: Later(None),
        at: Later(None),
    }
}

fn chain(record: &str) -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles_with(NAME, record));
    let push = chain.seat_awaiting::<Push>(PUSH);
    chain.seat::<Notices>(NOTICES);
    chain.seat::<Notices>(CLOSED_TO_PUSH);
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
    for gone in [0, 2, 9] {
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
    let refused = asked(&chain(CLOSED_TO_PUSH), Origin::Signed(KEY.to_vec()), 1).unwrap_err();
    assert_eq!(refused.code, program::code::UNAUTHORIZED);
}

#[test]
fn the_sender_alone_is_told_what_wakes_phones_and_where_an_account_saw_its_notices() {
    let chain = chain(NOTICES);
    let sender = || Origin::Signed(KEY.to_vec());
    let to_carry = Query::ToCarry { after: 1, limit: 1 };
    let received = Query::Received { account: OWNER };
    let next = ToCarry {
        items: vec![Open::from(carried(2))],
        through: 2,
        newest: 3,
    };
    let on = Some(vec![6; 32]);
    let seen = Received { through: 2, on };
    for (query, answer) in [
        (&to_carry, Reply::ToCarry(next)),
        (&received, Reply::Received(Some(seen))),
    ] {
        let told: Reply = chain.query_as(sender(), PUSH, query).unwrap();
        assert_eq!(told, answer);
        for other in [
            Origin::Signed(vec![7; 32]),
            Origin::Program("org/talk".into()),
        ] {
            let refused = chain.query_as::<_, Reply>(other, PUSH, query).unwrap_err();
            assert_eq!(refused.code, program::code::UNAUTHORIZED);
        }
    }
}

#[test]
fn the_sender_follows_how_far_the_notices_go_at_whichever_program_tells_them() {
    let chain = chain(NOTICES);
    let asked = Query::ToCarry { after: 0, limit: 0 };
    let of = abi::encode(&asked);
    let follows = Sealed::of::<followed_trait::Op>(&followed_trait::Query::Ask { of });
    let sender = Origin::Signed(KEY.to_vec());
    let followed_trait::Reply::Answer(answer) = chain.query_as(sender, PUSH, &follows).unwrap();
    let answered = answer.read().unwrap();
    let how_far = ToCarry {
        newest: 3,
        ..ToCarry::default()
    };
    let told: Reply = abi::decode(&answered.answer.unwrap()).unwrap();
    assert_eq!(told, Reply::ToCarry(how_far));
    let from = answered.from.unwrap();
    for program in [PUSH, NOTICES] {
        assert!(from.iter().any(|rows| rows.program == program), "{from:?}");
    }
}
