//! Each email op as a person reads it before signing.
use describe::{Description, Value, field};

use crate::{AccountNumber, Op};

fn accounts(readers: &[AccountNumber]) -> Value {
    Value::List(readers.iter().copied().map(Value::Account).collect())
}

pub fn describe(op: &Op) -> Description {
    let (title, fields) = match op {
        Op::Connect { carrier } => (
            format!("Connect {}'s mail", carrier.domain),
            vec![field("through", Value::text(carrier.service.clone()))],
        ),
        Op::Open { address, readers } => (
            format!("Open {address}"),
            vec![field("read by", accounts(readers))],
        ),
        Op::SetReaders { mailbox, readers } => (
            format!("Say who reads mailbox {mailbox}"),
            vec![field("read by", accounts(readers))],
        ),
        Op::Close { mailbox } => (
            format!("Close mailbox {mailbox} and delete its mail for good"),
            vec![],
        ),
        Op::SetKey { mailbox, .. } => (format!("Set mailbox {mailbox}'s key"), vec![]),
        Op::Said { .. } => ("Bring what a mail server says".to_owned(), vec![]),
        Op::Send { mailbox, .. } => (format!("Send a letter from mailbox {mailbox}"), vec![]),
        Op::SendAgain { mail, .. } => (format!("Send letter {mail} again"), vec![]),
        Op::Archive { thread, archived } => (
            match archived {
                true => format!("Archive mail thread {thread}"),
                false => format!("Bring mail thread {thread} back from the archive"),
            },
            vec![],
        ),
        Op::Delete { thread } => (format!("Delete mail thread {thread} for good"), vec![]),
        Op::Seen { thread, mail } => (
            format!("Seen mail thread {thread}"),
            vec![field("up to", Value::count(*mail))],
        ),
        Op::Wake { mail, .. } => (format!("Tell the carrier of letter {mail}"), vec![]),
        Op::OpenLanes => ("Open email's lane".to_owned(), vec![]),
        Op::CarryOn => ("Carry on with what is left in email".to_owned(), vec![]),
    };
    Description { title, fields }
}
