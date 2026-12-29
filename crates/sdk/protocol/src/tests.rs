use borsh::schema::{BorshSchemaContainer, Definition};
use crosspond_trait::mock::{self, StandIn};
use crosspond_trait::{LinkId, Linked};
use identity_contract::mock::HostIdentity;
use identity_contract::{Kind, Profile};
use program::{
    AccountNumber, Cause, Env, Error, ExecCtx, MessageId, MockHost, Program, QueryCtx, code,
};

use crate::{
    Entry, Peer, Protocol, Version, baseline, can_say, common, enveloped, from_baseline, record,
    version_of,
};
use echo::{Answer, Echo, Op};

mod first {
    use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

    #[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Op {
        Ping(u8),
    }

    #[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Answer {
        Done(u8),
    }
}

mod echo {
    use std::sync::OnceLock;

    use borsh::schema::BorshSchemaContainer;
    use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
    use program::{Error, ExecCtx};

    use super::{FIRST, SECOND, first, leaked};
    use crate::{Peer, Protocol, Version, record};

    #[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Op {
        Ping(u8),
        Shout(String),
    }

    #[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
    pub enum Answer {
        Done(u8),
        Said(String),
    }

    impl Protocol for Op {
        const ROLE: &'static str = "crosspond/echo";
        const VERSIONS: &'static [Version] = &[FIRST, SECOND];
        type Answer = Answer;

        fn records() -> &'static [&'static [u8]] {
            static RECORDS: OnceLock<Vec<&'static [u8]>> = OnceLock::new();
            RECORDS.get_or_init(|| {
                let first = BorshSchemaContainer::for_type::<(first::Op, first::Answer)>();
                vec![leaked(&first), leaked(&record::<Op>())]
            })
        }

        fn is_an_accounts_word(&self) -> bool {
            matches!(self, Op::Shout(_))
        }
    }

    pub trait Echo {
        fn ping(ctx: &ExecCtx, peer: &Peer, n: u8) -> Result<Answer, Error>;
        fn shout(ctx: &ExecCtx, peer: &Peer, text: String) -> Result<String, Error>;
    }

    pub fn take<M: Echo>(ctx: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
        match op {
            Op::Ping(n) => M::ping(ctx, peer, n),
            Op::Shout(text) => M::shout(ctx, peer, text).map(Answer::Said),
        }
    }
}

const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const HERE: AccountNumber = abi::FOREIGN | 4;
const LINK: u64 = 3;
const THEIRS: AccountNumber = 40;

fn leaked(schema: &BorshSchemaContainer) -> &'static [u8] {
    Box::leak(baseline(schema).unwrap().into_boxed_slice())
}

const FROM_ITS_ROLE: u64 = 5;
const FROM_ONE_OF_ITS_ACCOUNTS: u64 = 6;

struct Speaker;

impl Echo for Speaker {
    fn ping(_: &ExecCtx, peer: &Peer, n: u8) -> Result<Answer, Error> {
        assert_eq!((peer.link, peer.account, peer.here), (LINK, THEIRS, HERE));
        match n {
            0 => Ok(Answer::Said("nothing".to_owned())),
            n => Ok(Answer::Done(n.wrapping_add(peer.version[0]))),
        }
    }

    fn shout(_: &ExecCtx, _: &Peer, text: String) -> Result<String, Error> {
        Ok(text)
    }
}

const ENTRY: Entry = crate::entry!(Speaker: echo);

fn host(kind: Kind) -> MockHost {
    let host = MockHost::default();
    host.identity(vec![Profile {
        number: HERE,
        name: "them".to_owned(),
        kind,
    }]);
    host.sibling::<Crosspond>("crosspond", &MockHost::default());
    host
}

fn handing(message: u64) -> Env {
    Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        cause: Cause::Message(MessageId {
            program: "crosspond".to_owned(),
            seq: message,
        }),
        ..MockHost::env("echo")
    }
}

fn foreign() -> MockHost {
    host(Kind::Foreign {
        link: LINK,
        account: THEIRS,
    })
}

fn delivered(host: &MockHost, version: Version, op: &Op) -> Result<Answer, Error> {
    delivered_as(host, FROM_ITS_ROLE, version, op)
}

fn delivered_as(host: &MockHost, message: u64, version: Version, op: &Op) -> Result<Answer, Error> {
    let envelope = crate::Envelope {
        version,
        op: abi::encode(op),
    };
    let delivered = crate::Delivered {
        via: Some(Op::ROLE.to_owned()),
        op: abi::encode(&envelope),
    };
    (ENTRY.run)(&host.exec(handing(message)), HERE, &abi::encode(&delivered))?;
    Ok(abi::decode(&host.take_output()).unwrap())
}

#[test]
fn an_op_runs_in_the_version_it_is_written_in() {
    let host = foreign();
    assert_eq!(delivered(&host, FIRST, &Op::Ping(7)), Ok(Answer::Done(8)));
    assert_eq!(delivered(&host, SECOND, &Op::Ping(7)), Ok(Answer::Done(9)));
    let said = delivered(&host, SECOND, &Op::Shout("hi".to_owned()));
    assert_eq!(said, Ok(Answer::Said("hi".to_owned())));
}

#[test]
fn a_delivery_a_later_crosspond_wrote_a_field_after_still_runs() {
    let host = foreign();
    let mut envelope = abi::encode(&crate::Envelope {
        version: SECOND,
        op: abi::encode(&Op::Ping(7)),
    });
    envelope.extend_from_slice(&abi::encode(&1u64));
    let mut handed = abi::encode(&crate::Delivered {
        via: Some(Op::ROLE.to_owned()),
        op: envelope,
    });
    handed.extend_from_slice(&abi::encode(&2u64));
    (ENTRY.run)(&host.exec(handing(FROM_ITS_ROLE)), HERE, &handed).unwrap();
    assert_eq!(
        abi::decode::<Answer>(&host.take_output()).unwrap(),
        Answer::Done(9)
    );
}

#[test]
fn a_variant_past_its_version_is_refused_before_the_program_sees_it() {
    let host = foreign();
    let refused = delivered(&host, FIRST, &Op::Shout("hi".to_owned())).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(host.take_output().is_empty());
}

#[test]
fn an_answer_outside_its_version_is_refused() {
    let host = foreign();
    let refused = delivered(&host, FIRST, &Op::Ping(0)).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(host.take_output().is_empty());
    let said = delivered(&host, SECOND, &Op::Ping(0));
    assert_eq!(said, Ok(Answer::Said("nothing".to_owned())));
}

#[test]
fn a_version_no_protocol_of_the_entry_speaks_is_refused_naming_those_it_does() {
    let refused = delivered(&foreign(), [9; 32], &Op::Ping(7)).unwrap_err();
    assert_eq!(refused.code, code::UNSUPPORTED);
    let spoken = [FIRST, SECOND].map(|version| abi::hex(version.as_slice()));
    let speaks = format!("it speaks {} in {}", Op::ROLE, spoken.join(", "));
    assert!(refused.message.ends_with(&speaks), "{refused:?}");
}

#[test]
fn an_account_of_this_network_is_no_peer() {
    let refused = delivered(&host(Kind::User), FIRST, &Op::Ping(7)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn the_entry_names_each_version_its_protocols_speak() {
    assert_eq!(ENTRY.speaks, &[(Op::ROLE, Op::VERSIONS)]);
}

struct Crosspond;

impl Program for Crosspond {
    const NAME: &'static str = "crosspond";
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Crosspond: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl StandIn for Crosspond {
    fn linked(ctx: &QueryCtx, link: LinkId, role: Option<String>) -> Result<Option<Linked>, Error> {
        assert_eq!((link, role.as_deref()), (LINK, Some(Op::ROLE)));
        let row = mock::confirmed([4; 32], "there", 3);
        Ok(Some(mock::linked(row, ctx.record("heard")?.flatten())))
    }

    fn sent_over(_: &QueryCtx, message: u64, role: &str) -> Result<Option<LinkId>, Error> {
        Ok((message == FROM_ITS_ROLE && role == Op::ROLE).then_some(LINK))
    }
}

fn linked(heard: Option<Vec<Version>>) -> QueryCtx {
    let host = MockHost::default();
    let crosspond = MockHost::default();
    crosspond
        .exec(MockHost::env("crosspond"))
        .put("heard", &heard);
    host.sibling::<Crosspond>("crosspond", &crosspond);
    host.query(Env {
        roles: MockHost::roles_with(abi::role::CROSSPOND, "crosspond"),
        ..MockHost::env("echo")
    })
}

fn written(heard: Option<&[Version]>, op: &Op) -> Version {
    let ctx = linked(heard.map(<[Version]>::to_vec));
    let common = common::<Op>(&ctx, LINK).unwrap();
    let envelope = enveloped(common, op).unwrap();
    assert_eq!(envelope.op, abi::encode(op));
    envelope.version
}

#[test]
fn an_op_is_written_in_the_newest_version_both_ends_speak() {
    let ping = Op::Ping(7);
    assert_eq!(written(Some(&[FIRST]), &ping), FIRST);
    assert_eq!(written(Some(&[SECOND, FIRST]), &ping), SECOND);
    assert_eq!(written(Some(&[[9; 32], FIRST]), &ping), FIRST);
}

#[test]
fn an_op_is_written_in_the_oldest_version_that_has_it_where_none_is_known_to_be_common() {
    let shout = Op::Shout("hi".to_owned());
    for heard in [None, Some([].as_slice()), Some([[9; 32]].as_slice())] {
        assert_eq!(written(heard, &Op::Ping(7)), FIRST);
        assert_eq!(written(heard, &shout), SECOND);
    }
}

#[test]
fn an_op_the_version_in_common_has_no_word_for_is_written_in_the_oldest_that_has() {
    let shout = Op::Shout("hi".to_owned());
    assert_eq!(written(Some(&[FIRST]), &shout), SECOND);
}

#[test]
fn a_word_is_waited_for_only_from_an_end_whose_version_has_it() {
    let shout = Op::Shout("hi".to_owned());
    let says = |heard: Option<Vec<Version>>| can_say::<Op>(&linked(heard), LINK, &shout).unwrap();
    assert!(says(Some(vec![SECOND, FIRST])));
    assert!(!says(Some(vec![FIRST])));
    assert!(!says(None));
}

#[test]
fn a_record_reads_back_as_itself_and_names_its_version() {
    let written = baseline(&record::<Op>()).unwrap();
    let read = from_baseline(&written).unwrap();
    assert_eq!(baseline(&read).unwrap(), written);
    let [first, second] = Op::records() else {
        panic!("two records");
    };
    assert_eq!(*second, written.as_slice());
    assert_ne!(version_of(first), version_of(second));
    assert_eq!(version_of(second), version_of(&written));
}

#[test]
fn an_account_says_only_what_the_protocol_gives_accounts_whatever_the_bytes_claim() {
    let said = |message, op: &Op| delivered_as(&foreign(), message, SECOND, op);
    let shout = Op::Shout("hi".to_owned());
    for message in [FROM_ITS_ROLE, FROM_ONE_OF_ITS_ACCOUNTS] {
        assert_eq!(said(message, &shout), Ok(Answer::Said("hi".to_owned())));
    }
    assert_eq!(said(FROM_ITS_ROLE, &Op::Ping(7)), Ok(Answer::Done(9)));
    let refused = said(FROM_ONE_OF_ITS_ACCOUNTS, &Op::Ping(7)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_record_of_lists_of_itself_is_refused_and_a_tree_is_read() {
    let listed = |of: &str| Definition::Sequence {
        length_width: 4,
        length_range: 0..=u64::from(u32::MAX),
        elements: of.to_owned(),
    };
    let own = [("Own".to_owned(), listed("Own"))].into();
    let refused = from_baseline(leaked(&BorshSchemaContainer::new("Own".into(), own)));
    assert!(refused.unwrap_err().contains("Own is only lists"));

    let node = Definition::Enum {
        tag_width: 1,
        variants: vec![
            (0, "Leaf".into(), "()".into()),
            (1, "Nodes".into(), "Vec<Node>".into()),
        ],
    };
    let tree = [
        ("()".to_owned(), Definition::Primitive(0)),
        ("Node".to_owned(), node),
        ("Vec<Node>".to_owned(), listed("Node")),
    ];
    let tree = BorshSchemaContainer::new("Node".into(), tree.into());
    assert_eq!(from_baseline(leaked(&tree)), Ok(tree));
}
