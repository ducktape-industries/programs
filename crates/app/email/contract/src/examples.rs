//! A working value of each email op and query, as `#[tool_op]` and `#[tool_query]` name them: what
//! an agent edits rather than build one from the schema.
use crate::{
    Blank, BlobId, Carrier, Op, PageRequest, Place, Principal, Query, Said, Sealed, Signed,
    Statement, Wording,
};

fn page() -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(20),
    }
}

fn sealed() -> Sealed {
    Sealed {
        id: [7; 32],
        key: 1,
        content: vec![7; 1168],
        envelope: vec![7; 64],
        body: vec![BlobId::Sha256([7; 32])],
        size: 2048,
    }
}

pub(crate) fn connect() -> Op {
    Op::Connect {
        carrier: Carrier {
            domain: "example.org".into(),
            service: "example-mail".into(),
            signs: [7; 32],
            opens: vec![7; 1216],
        },
    }
}

pub(crate) fn open() -> Op {
    Op::Open {
        address: "support@example.org".into(),
        readers: vec![15, 18],
    }
}

pub(crate) fn set_readers() -> Op {
    Op::SetReaders {
        mailbox: 1,
        readers: vec![15],
    }
}

pub(crate) fn set_key() -> Op {
    Op::SetKey {
        mailbox: 1,
        public: vec![7; 1216],
        post: 1,
    }
}

fn signed() -> Signed {
    let statement = Statement {
        network: b"example-0a1b2c3d".to_vec(),
        program: crate::PROGRAM.into(),
        said: Said::CameTo {
            address: "support@example.org".into(),
            sealed: sealed(),
            place: Place::default(),
        },
    };
    Signed {
        statement: abi::encode(&statement),
        signature: vec![7; 64],
    }
}

pub(crate) fn said() -> Op {
    Op::Said { signed: signed() }
}

pub(crate) fn send() -> Op {
    Op::Send {
        mailbox: 1,
        thread: Some(3),
        sealed: sealed(),
        to_carrier: vec![7; 1168],
    }
}

pub(crate) fn send_again() -> Op {
    Op::SendAgain {
        mail: 4,
        to_carrier: vec![7; 1168],
    }
}

pub(crate) fn archive() -> Op {
    Op::Archive {
        thread: 3,
        archived: true,
    }
}

pub(crate) fn delete() -> Op {
    Op::Delete { thread: 3 }
}

pub(crate) fn seen() -> Op {
    Op::Seen { thread: 3, mail: 4 }
}

pub(crate) fn wake() -> Op {
    Op::Wake {
        mail: 4,
        attempt: 1,
    }
}

pub(crate) fn open_lanes() -> Op {
    Op::OpenLanes
}

pub(crate) fn carry_on() -> Op {
    Op::CarryOn
}

pub(crate) fn close() -> Op {
    Op::Close { mailbox: 1 }
}

const BOOKINGS: &str = "ducktape-industries/tables";

fn blank(name: &str, most: u32, example: &str) -> Blank {
    Blank {
        name: name.into(),
        most,
        example: example.into(),
    }
}

/// Words an app might ask to send.
pub fn wording() -> Wording {
    Wording {
        name: "Table booked".into(),
        whom: "the guest who booked".into(),
        sender: "Maru Kitchen".into(),
        subject: "Your table on {day} is booked".into(),
        text: "Hello {guest},\n\nyour table is booked for {day} at {time}.\n\nTo change or cancel it, answer this email.\n\nMaru Kitchen"
            .into(),
        blanks: vec![
            blank("guest", 40, "Mina Park"),
            blank("day", 30, "Saturday 9 January"),
            blank("time", 20, "7 pm"),
        ],
    }
}

pub(crate) fn allow_app() -> Op {
    Op::AllowApp {
        address: "booking@example.org".into(),
        program: BOOKINGS.into(),
        words: wording(),
        a_day: 50,
    }
}

pub(crate) fn stop_app() -> Op {
    Op::StopApp {
        address: "booking@example.org".into(),
        program: BOOKINGS.into(),
        words: None,
    }
}

pub(crate) fn limit_apps() -> Op {
    Op::LimitApps { a_day: 100 }
}

pub(crate) fn wake_asked() -> Op {
    Op::WakeAsked {
        mailbox: 1,
        id: sealed().id,
    }
}

pub(crate) fn carriers() -> Query {
    Query::Carriers { page: page() }
}

pub(crate) fn mailboxes() -> Query {
    Query::Mailboxes {
        reader: Some(15),
        page: page(),
    }
}

pub(crate) fn mailbox() -> Query {
    Query::Mailbox { mailbox: 1 }
}

pub(crate) fn at_address() -> Query {
    Query::AtAddress {
        address: "support@example.org".into(),
    }
}

pub(crate) fn names() -> Query {
    Query::Names {
        mailbox: 2,
        page: page(),
    }
}

pub(crate) fn takes() -> Query {
    Query::Takes {
        address: "mina+orders@example.org".into(),
    }
}

pub(crate) fn threads() -> Query {
    Query::Threads {
        mailbox: 1,
        archived: false,
        reader: 15,
        page: page(),
    }
}

pub(crate) fn all_threads() -> Query {
    Query::AllThreads {
        archived: false,
        reader: 15,
        page: page(),
    }
}

pub(crate) fn unread() -> Query {
    Query::Unread {
        reader: 15,
        mailboxes: vec![1, 2],
    }
}

pub(crate) fn thread() -> Query {
    Query::Thread {
        thread: 3,
        reader: 15,
    }
}

pub(crate) fn mails() -> Query {
    Query::Mails {
        thread: 3,
        page: page(),
    }
}

pub(crate) fn mail() -> Query {
    Query::Mail { mail: 4 }
}

pub(crate) fn kept_as() -> Query {
    Query::KeptAs {
        mailbox: 1,
        id: sealed().id,
    }
}

pub(crate) fn apps() -> Query {
    Query::Apps {
        mailbox: 1,
        page: page(),
    }
}

pub(crate) fn together() -> Query {
    Query::Together
}

pub(crate) fn written_for() -> Query {
    Query::WrittenFor { mail: 4 }
}

pub(crate) fn to_write() -> Query {
    Query::ToWrite {
        mailbox: 1,
        id: sealed().id,
    }
}

pub(crate) fn wanted() -> Query {
    Query::Wanted { signed: signed() }
}

fn place() -> (String, String) {
    (crate::MAILBOX.into(), "1".into())
}

pub fn discussable() -> Query {
    let (kind, id) = place();
    Query::Discussable { kind, id }
}

pub fn may_post() -> Query {
    let (kind, id) = place();
    Query::MayPost {
        kind,
        id,
        sender: Principal::Account(15),
    }
}

pub fn members() -> Query {
    let (kind, id) = place();
    Query::Members {
        kind,
        id,
        accounts: vec![15, 21],
    }
}

pub fn label() -> Query {
    let (kind, id) = place();
    Query::Label { kind, id }
}

fn new_mail() -> Box<notifier_trait::Reported> {
    use notifier_trait::{Actor, Cause, Change, Kind, Object, Reason, Reported, Source};
    Box::new(Reported(Change {
        seq: 12,
        source: Source {
            program: crate::PROGRAM.into(),
            object: Object::new(crate::THREAD, "3").expect("an object has a kind and an id"),
        },
        revision: 1,
        recipient: 15,
        reason: Reason::Report,
        kind: Kind::Added,
        detail: Vec::new(),
        actor: Actor::System,
        cause: Cause::Direct,
        height: 4_200_000,
    }))
}

pub(crate) fn words() -> Query {
    let change = new_mail();
    Query::Words { change }
}

pub(crate) fn drawn() -> Query {
    let change = new_mail();
    Query::Drawn { change }
}
