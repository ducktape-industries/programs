//! A working value of each release op and query, as `#[tool_op]` and `#[tool_query]` name them:
//! what an agent edits rather than build one from the schema.
use crate::{BlobId, Carried, Code, Delivery, Op, PageRequest, Params, Query, What};

fn code() -> Code {
    Code {
        blob: BlobId::Sha256([7; 32]),
        len: 1_048_576,
    }
}

pub(crate) fn publish() -> Op {
    Op::Publish {
        channel: "stable".into(),
        what: What::Program {
            name: "ducktape-industries/chat".into(),
            code: code(),
            params: Params::Kept,
        },
        note: "Chat keeps a draft per thread.".into(),
        source: Some("duck://example-0a1b2c3d/@ducktape-industries/forge/programs/commit/0123456789abcdef0123456789abcdef01234567".into()),
        tag: None,
    }
}

pub(crate) fn follow() -> Op {
    Op::Follow {
        link: 1,
        channel: "stable".into(),
        auto: true,
        ring: Some(21),
    }
}

pub(crate) fn unfollow() -> Op {
    Op::Unfollow {
        link: 1,
        channel: "stable".into(),
    }
}

pub(crate) fn settings() -> Op {
    Op::Settings {
        link: 1,
        channel: "stable".into(),
        auto: false,
        ring: Some(21),
    }
}

pub(crate) fn settings_edit() -> Op {
    Op::SettingsEdit {
        link: 1,
        channel: "stable".into(),
        auto: None,
        ring: Some(crate::Ring::Account(21)),
    }
}

pub(crate) fn follow_network() -> Op {
    Op::FollowNetwork {
        network: [9; 32],
        channel: "stable".into(),
        auto: true,
        ring: Some(21),
    }
}

pub(crate) fn unfollow_network() -> Op {
    Op::UnfollowNetwork {
        network: [9; 32],
        channel: "stable".into(),
    }
}

pub(crate) fn source() -> Op {
    Op::Source {
        subject: "program:ducktape-industries/chat".into(),
        link: 1,
        channel: "stable".into(),
    }
}

pub(crate) fn go() -> Op {
    Op::Go { arrival: 1 }
}

pub(crate) fn withdraw() -> Op {
    Op::Withdraw { arrival: 1 }
}

pub(crate) fn send() -> Op {
    Op::Send {
        channel: "stable".into(),
        n: 1,
    }
}

pub(crate) fn catch_up() -> Op {
    Op::CatchUp {
        channel: "stable".into(),
        link: 1,
    }
}

pub(crate) fn answered() -> Op {
    Op::Answered {
        link: 1,
        channel: "stable".into(),
        delivery: Delivery {
            to: 1,
            seq: 1,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn carried() -> Op {
    Op::Carried {
        arrival: 1,
        carried: Carried::example(),
    }
}

pub(crate) fn published() -> Query {
    Query::Published {
        channel: "stable".into(),
        page: PageRequest::default(),
    }
}

pub(crate) fn release() -> Query {
    Query::Release {
        channel: "stable".into(),
        n: 1,
    }
}

pub(crate) fn subscribers() -> Query {
    Query::Subscribers {
        channel: "stable".into(),
        page: PageRequest::default(),
    }
}

pub(crate) fn follows() -> Query {
    Query::Follows {
        page: PageRequest::default(),
    }
}

pub(crate) fn wanted() -> Query {
    Query::Wanted {
        page: PageRequest::default(),
    }
}

pub(crate) fn followed() -> Query {
    Query::Followed {
        network: [7; 32],
        channel: "stable".into(),
    }
}

pub(crate) fn followable() -> Query {
    Query::Followable {
        page: PageRequest::default(),
    }
}

pub(crate) fn sources() -> Query {
    Query::Sources {
        page: PageRequest::default(),
    }
}

pub(crate) fn arrival() -> Query {
    Query::Arrival { n: 1 }
}

pub(crate) fn arrivals() -> Query {
    Query::Arrivals {
        page: PageRequest::default(),
    }
}

pub(crate) fn go_latest() -> Op {
    Op::GoLatest { after: None }
}

pub(crate) fn latest() -> Query {
    Query::Latest {
        page: PageRequest::default(),
        asker: Some(15),
    }
}

pub(crate) fn notes() -> Query {
    Query::Notes {
        codes: vec![code().blob],
    }
}

pub(crate) fn checksums() -> Query {
    Query::Checksums {
        codes: vec![code().blob],
    }
}

pub(crate) fn compare() -> Query {
    let released = release_protocol::Released {
        channel: "stable".into(),
        n: 1,
        what: What::Program {
            name: "example/notes".into(),
            code: code(),
            params: Params::Kept,
        },
        note: String::new(),
        source: Some("duck://example-0a1b2c3d/@example/forge/notes/commit/4f1c".into()),
        tag: None,
    };
    let issued = crate::Checksum::of(&released, "example-0a1b2c3d", vec![vec![7; 32]]);
    Query::Compare {
        code: code().blob,
        checksum: issued.text(),
    }
}

pub(crate) fn judge() -> Op {
    Op::Judge { arrival: 1 }
}

pub(crate) fn judge_refused() -> Op {
    Op::JudgeRefused {
        arrival: 1,
        refused: refused(),
    }
}

fn refused() -> scheduler_role::RunRefused {
    scheduler_role::RunRefused {
        entry: 4_410,
        refusal: abi::Refusal::new("exhausted", "the run ran out of fuel"),
    }
}

pub(crate) fn hear() -> Op {
    Op::Hear { after: None }
}

pub(crate) fn origin_told() -> Op {
    Op::OriginTold {
        arrival: 1,
        code: BlobId::Sha256([7; 32]),
        delivery: Delivery {
            to: 1,
            seq: 1,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn origins() -> Query {
    Query::Origins {
        link: 1,
        codes: vec![BlobId::Sha256([7; 32])],
    }
}

pub(crate) fn taken() -> Op {
    Op::Taken {
        channel: "stable".into(),
        link: 1,
        n: 1,
        delivery: Delivery {
            to: 1,
            seq: 1,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn answers() -> Query {
    Query::Answers {
        channel: "stable".into(),
        page: PageRequest::default(),
    }
}

pub fn words() -> Query {
    use notifier_trait::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Query::Words {
        change: Box::new(Reported(Change {
            seq: 12,
            source: Source {
                program: crate::PROGRAM.into(),
                object: Object::new(crate::OBJECT, "3").expect("an object has a kind and an id"),
            },
            revision: 1,
            recipient: 18,
            reason: Reason::Result,
            kind: Kind::Added,
            detail: Vec::new(),
            actor: Actor::Account(21),
            cause: Cause::Direct,
            height: 4_200_000,
        })),
    }
}

pub(crate) fn bundle() -> Op {
    Op::Bundle {
        channel: "stable".into(),
        note: "Rooms open faster, and a draft is kept in each thread.".into(),
    }
}

pub(crate) fn send_bundle() -> Op {
    Op::SendBundle {
        channel: "stable".into(),
    }
}

pub(crate) fn bundle_taken() -> Op {
    Op::BundleTaken {
        channel: "stable".into(),
        link: 1,
        n: 3,
        word: 1,
        delivery: Delivery {
            to: 1,
            seq: 1,
            result: Ok(Vec::new()),
        },
    }
}

pub(crate) fn ask_for_votes() -> Op {
    Op::AskForVotes {
        link: 1,
        channel: "stable".into(),
    }
}

pub fn not_asked() -> Op {
    Op::NotAsked {
        link: 1,
        channel: "stable".into(),
        refused: refused(),
    }
}

pub(crate) fn coming() -> Query {
    Query::Coming {
        page: PageRequest::default(),
    }
}

fn a_switch() -> Vec<String> {
    let network = abi::hex(&[7; 32]);
    let node = ["https", "net.example.org"].map(str::to_owned);
    [crate::FROM.to_owned(), network]
        .into_iter()
        .chain(node)
        .collect()
}

pub(crate) fn link_previews() -> Query {
    Query::LinkPreviews(store::labels::LinkPreviews {
        paths: vec![a_switch()],
        page: PageRequest::first(20),
    })
}

pub(crate) fn link_actions() -> Query {
    Query::LinkActions {
        path: a_switch(),
        reader: 7,
    }
}
