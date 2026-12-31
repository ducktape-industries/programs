//! A working value of each op and query of the role, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use abi::Scheme;

use crate::{
    Answering, Asker, Change, Computer, Consent, Crossing, Doing, Ground, NamedOp, Nature, Op,
    Opening, PageRequest, Party, Query, Ran, Reference, Refusal, ResourceAddress, Rights, Script,
    SentAt, Which, WholeOp,
};

fn key() -> Vec<u8> {
    b"an-example-public-key-32-bytes!!".to_vec()
}

pub(crate) fn create() -> Op {
    Op::Create {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
    }
}

pub(crate) fn add_key() -> Op {
    let consent = Consent {
        key: key(),
        account: 21,
        expires_at: u64::MAX,
        proof: vec![0; 64],
    };
    Op::AddKey {
        scheme: Scheme::Ed25519,
        label: Some("laptop".into()),
        consent,
    }
}

pub(crate) fn add_guard() -> Op {
    let consent = Consent {
        key: key(),
        account: 21,
        expires_at: u64::MAX,
        proof: vec![0; 64],
    };
    Op::AddGuard {
        scheme: Scheme::MlDsa65,
        label: Some("Mina's iPhone".into()),
        consent,
        beside: Vec::new(),
    }
}

pub(crate) fn guards() -> Query {
    Query::Guards {
        account: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn agree_ahead_to() -> Op {
    Op::AgreeAheadTo { by: 21 }
}

pub(crate) fn stop_asking() -> Op {
    Op::StopAsking { request: 7 }
}

pub(crate) fn invite_of() -> Query {
    Query::Invite { key: key() }
}

pub(crate) fn invite() -> Op {
    Op::Invite { key: key() }
}

pub(crate) fn invite_node() -> Op {
    Op::InviteNode {
        key: None,
        owner: None,
    }
}

pub(crate) fn create_invited() -> Op {
    Op::CreateInvited {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
        invite: key(),
        proof: vec![0; 64],
    }
}

pub(crate) fn add_key_invited() -> Op {
    let Op::AddKey {
        scheme,
        label,
        consent,
    } = add_key()
    else {
        unreachable!("add_key is an AddKey")
    };
    Op::AddKeyInvited {
        scheme,
        label,
        consent,
        invite: key(),
        proof: vec![0; 64],
    }
}

pub(crate) fn ask_to_join() -> Op {
    Op::AskToJoin {
        scheme: Scheme::Ed25519,
        hello: vec![0; 33],
    }
}

pub(crate) fn answer_asking() -> Op {
    Op::AnswerAsking {
        request: 7,
        hello: vec![0; 33],
        sealed: vec![0; 132],
    }
}

pub(crate) fn asking() -> Query {
    Query::Asking { place: 7 }
}

pub(crate) fn asking_answers() -> Query {
    Query::AskingAnswers {
        request: 7,
        from: 0,
        limit: 20,
    }
}

pub(crate) fn remove_key() -> Op {
    Op::RemoveKey {
        account: 21,
        key: key(),
    }
}

pub(crate) fn set_name() -> Op {
    Op::SetName {
        account: 21,
        name: "tech".into(),
    }
}

pub(crate) fn revoke_many() -> Op {
    Op::RevokeMany {
        accounts: vec![112, 113, 114],
    }
}

pub(crate) fn of_key() -> Query {
    Query::OfKey { key: key() }
}

pub(crate) fn profile() -> Query {
    Query::Profile { number: 21 }
}

pub(crate) fn get() -> Query {
    Query::Get { number: 21 }
}

pub(crate) fn generation() -> Query {
    Query::Generation { key: key() }
}

pub(crate) fn block() -> Op {
    Op::Block {
        account: 40,
        blocked: true,
    }
}

pub(crate) fn add_reader_key() -> Op {
    Op::AddReaderKey {
        account: 18,
        scheme: Scheme::Ed25519,
        key: key(),
        label: Some("push server".into()),
    }
}

pub(crate) fn reads_as() -> Query {
    Query::ReadsAs { key: key() }
}

pub(crate) fn of_foreign() -> Query {
    Query::OfForeign {
        link: 1,
        account: 18,
    }
}

pub(crate) fn crossed() -> Op {
    let card = Crossing {
        name: "Mina".into(),
        avatar: None,
        updated_at: 1_800_000_000_000,
        nature: Nature::Person.into(),
        keys: Default::default(),
    };
    Op::Crossed {
        link: 1,
        account: 18,
        card: card.into(),
        pictured: false,
    }
}

pub(crate) fn crossing() -> Query {
    Query::Crossing { number: 18 }
}

pub(crate) fn opens() -> Query {
    Query::Opens { key: key() }
}

pub(crate) fn node_invite() -> Query {
    Query::NodeInvite { key: key() }
}

pub(crate) fn ephemeral_keys() -> Query {
    Query::EphemeralKeys {
        place: Some(a_page()),
        page: PageRequest::first(20),
    }
}

pub(crate) fn who() -> Query {
    Query::Who {
        are: vec![Reference::Account(21), Reference::Name("Ada".into())],
    }
}

pub(crate) fn find() -> Query {
    Query::Find {
        which: Which::Named {
            starts: "ada".into(),
            programs: false,
        },
        page: PageRequest::first(20),
    }
}

pub(crate) fn read_for() -> Query {
    Query::ReadFor {
        asker: Asker::Key(key()),
    }
}

fn squash_merge() -> NamedOp {
    NamedOp {
        program: "ducktape-industries/forge".into(),
        op: "squash_merge".into(),
    }
}

fn a_page() -> ResourceAddress {
    ResourceAddress {
        program: "ducktape-industries/pages".into(),
        kind: "page".into(),
        id: "1200".into(),
    }
}

pub(crate) fn set_account() -> Op {
    Op::SetAccount {
        account: 40,
        changes: vec![
            Change::Name("scout".into()),
            Change::Bio(Some("Finds what was written down.".into())),
            Change::Status(None),
            Change::Answers(Answering::NarrowedTo(Party::Account(17))),
        ],
    }
}

pub(crate) fn make_agent() -> Op {
    let script = Script {
        calls: "ducktape-industries/harness".into(),
        config: "/home/scout/md".into(),
    };
    Op::MakeAgent {
        name: "scout".into(),
        manager: None,
        changes: vec![
            Change::Bio(Some("Finds what was written down.".into())),
            Change::Script(Some(script)),
        ],
    }
}

pub(crate) fn pause() -> Op {
    Op::Pause {
        account: 40,
        paused: true,
    }
}

pub(crate) fn act_as() -> Op {
    Op::ActAs {
        account: 15,
        by: None,
        what: Doing::Ops(vec![WholeOp {
            program: "ducktape-industries/forge".into(),
            op: vec![7],
        }]),
    }
}

pub(crate) fn set_computer() -> Op {
    Op::SetComputer {
        key: vec![0x35; 32],
        to: Computer::Acts,
    }
}

pub(crate) fn set_ephemeral_key() -> Op {
    Op::SetEphemeralKey {
        key: key(),
        opens: Some(Opening {
            place: a_page(),
            rights: Rights::Read,
            until: 1_801_393_200_000,
            proof: vec![0; 64],
        }),
    }
}

pub(crate) fn publish_recovery_key() -> Op {
    Op::PublishRecoveryKey {
        scheme: "hpke-x-wing-06".into(),
        sealing_key: vec![0; 4],
    }
}

pub(crate) fn recovery_keys() -> Query {
    Query::RecoveryKeys {
        account: 21,
        page: PageRequest::first(20),
    }
}

pub(crate) fn acts_as() -> Query {
    Query::ActsAs {
        among: vec![15],
        on: Ground::Entrusted {
            by: 21,
            op: squash_merge(),
        },
    }
}

pub(crate) fn done_by() -> Query {
    Query::DoneBy {
        ops: vec![Ran::At(SentAt {
            account: 15,
            program: "ducktape-industries/forge".into(),
            height: 6_100_000,
        })],
    }
}

pub(crate) fn refuses() -> Query {
    Query::Refuses {
        pairs: vec![(21, 40), (40, 21)],
        why: Refusal::Blocked,
    }
}

pub(crate) fn guests_answered_by() -> Query {
    Query::GuestsAnsweredBy
}
