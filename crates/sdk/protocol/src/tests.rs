use std::sync::OnceLock;

use borsh::schema::{BorshSchemaContainer, Definition};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::mock::HostIdentity;
use identity_contract::{Kind, Profile};
use program::{AccountNumber, Env, Error, ExecCtx, MockHost, code};

use crate::{
    Entry, Peer, Protocol, Speaks, Version, baseline, chosen, from_baseline, record, version_of,
};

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

#[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Op {
    Ping(u8),
    Shout(String),
}

#[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Answer {
    Done(u8),
    Said(String),
}

const FIRST: Version = [1; 32];
const SECOND: Version = [2; 32];
const HERE: AccountNumber = abi::FOREIGN | 4;
const LINK: u64 = 3;
const THEIRS: AccountNumber = 40;

struct Echo;

fn leaked(schema: &BorshSchemaContainer) -> &'static [u8] {
    Box::leak(baseline(schema).unwrap().into_boxed_slice())
}

impl Protocol for Echo {
    const ROLE: &'static str = "crosspond/echo";
    const VERSIONS: &'static [Version] = &[FIRST, SECOND];
    type Op = Op;
    type Answer = Answer;

    fn records() -> &'static [&'static [u8]] {
        static RECORDS: OnceLock<Vec<&'static [u8]>> = OnceLock::new();
        RECORDS.get_or_init(|| {
            let first = BorshSchemaContainer::for_type::<(first::Op, first::Answer)>();
            vec![leaked(&first), leaked(&record::<Echo>())]
        })
    }
}

struct Speaker;

impl Speaks<Echo> for Speaker {
    fn take(_: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
        assert_eq!((peer.link, peer.account, peer.here), (LINK, THEIRS, HERE));
        match op {
            Op::Ping(0) => Ok(Answer::Said(
                peer.via
                    .clone()
                    .unwrap_or_else(|| "a plain send".to_owned()),
            )),
            Op::Ping(n) => Ok(Answer::Done(n.wrapping_add(peer.version[0]))),
            Op::Shout(text) => Ok(Answer::Said(text)),
        }
    }
}

const ENTRY: Entry = crate::entry!(Speaker: Echo);

fn host(kind: Kind) -> MockHost {
    let host = MockHost::default();
    host.identity(vec![Profile {
        number: HERE,
        name: "them".to_owned(),
        kind,
    }]);
    host
}

fn foreign() -> MockHost {
    host(Kind::Foreign {
        link: LINK,
        account: THEIRS,
    })
}

fn delivered(host: &MockHost, version: Version, op: &Op) -> Result<Answer, Error> {
    delivered_via(host, Some(Echo::ROLE.to_owned()), version, op)
}

fn delivered_via(
    host: &MockHost,
    via: Option<String>,
    version: Version,
    op: &Op,
) -> Result<Answer, Error> {
    let envelope = crate::Envelope {
        version,
        op: abi::encode(op),
    };
    let delivered = crate::Delivered {
        via,
        op: abi::encode(&envelope),
    };
    let env: Env = MockHost::env("echo");
    (ENTRY.run)(&host.exec(env), HERE, &abi::encode(&delivered))?;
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
        via: Some(Echo::ROLE.to_owned()),
        op: envelope,
    });
    handed.extend_from_slice(&abi::encode(&2u64));
    let env: Env = MockHost::env("echo");
    (ENTRY.run)(&host.exec(env), HERE, &handed).unwrap();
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
    assert_eq!(said, Ok(Answer::Said(Echo::ROLE.to_owned())));
}

#[test]
fn a_version_no_protocol_of_the_entry_speaks_is_unheard() {
    let refused = delivered(&foreign(), [9; 32], &Op::Ping(7)).unwrap_err();
    assert_eq!(refused.code, code::UNSUPPORTED);
}

#[test]
fn an_account_of_this_network_is_no_peer() {
    let refused = delivered(&host(Kind::User), FIRST, &Op::Ping(7)).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn the_entry_names_each_version_its_protocols_speak() {
    assert_eq!(ENTRY.speaks, &[(Echo::ROLE, Echo::VERSIONS)]);
}

#[test]
fn a_send_is_written_in_the_newest_version_both_ends_speak() {
    assert_eq!(chosen::<Echo>(&[FIRST]), Some(FIRST));
    assert_eq!(chosen::<Echo>(&[SECOND, FIRST]), Some(SECOND));
    assert_eq!(chosen::<Echo>(&[[9; 32], FIRST]), Some(FIRST));
    assert_eq!(chosen::<Echo>(&[[9; 32]]), None);
}

#[test]
fn a_record_reads_back_as_itself_and_names_its_version() {
    let written = baseline(&record::<Echo>()).unwrap();
    let read = from_baseline(&written).unwrap();
    assert_eq!(baseline(&read).unwrap(), written);
    let [first, second] = Echo::records() else {
        panic!("two records");
    };
    assert_eq!(*second, written.as_slice());
    assert_ne!(version_of(first), version_of(second));
    assert_eq!(version_of(second), version_of(&written));
}

#[test]
fn the_peer_names_the_role_a_packet_came_through() {
    let plain = delivered_via(&foreign(), None, SECOND, &Op::Ping(0));
    assert_eq!(plain, Ok(Answer::Said("a plain send".to_owned())));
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
