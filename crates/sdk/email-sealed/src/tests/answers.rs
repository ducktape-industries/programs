//! Whom a line of addresses names, and whom an answer to a mail goes to.
use email_contract::{Sealed, Stamp};

use super::*;

const OURS: &str = "support@example.org";

fn person(name: &str, address: &str) -> Person {
    Person {
        name: name.to_owned(),
        address: address.to_owned(),
    }
}

#[test]
fn a_line_names_people_by_address_or_by_name_and_address() {
    let line = "mina@example.com; Mina Park <mina@example.org>, \"Lee, Jun\" <jun@example.org>,";
    let named = vec![
        person("", "mina@example.com"),
        person("Mina Park", "mina@example.org"),
        person("Lee, Jun", "jun@example.org"),
    ];
    assert_eq!(people(line), Ok(named.clone()));
    let again: Vec<String> = named.iter().map(written).collect();
    assert_eq!(people(&again.join(", ")), Ok(named));
    assert_eq!(people(" "), Ok(Vec::new()));
    assert_eq!(people("mina"), Err("mina".to_owned()));
}

fn mail(way: Way) -> Mail {
    Mail {
        id: 7,
        mailbox: 1,
        thread: 7,
        way,
        kept: Stamp { height: 1, time: 1 },
        sealed: Sealed {
            id: [7; email_contract::ID],
            key: 1,
            content: Vec::new(),
            envelope: Vec::new(),
            body: Vec::new(),
            size: 0,
        },
    }
}

#[test]
fn an_answer_goes_where_its_mail_asks_and_to_the_others_on_it_only_when_its_writer_says_so() {
    let (mina, desk) = (
        person("Mina Park", "mina@example.com"),
        person("", "desk@example.com"),
    );
    let jun = person("Jun Lee", "jun@example.com");
    let read = Read {
        from: mina,
        reply_to: vec![desk.clone()],
        to: vec![person("", "Support@example.org"), desk.clone()],
        cc: vec![jun.clone()],
        subject: "Invoice".to_owned(),
        id: Some("b2@example.com".to_owned()),
        refers: vec!["a1@example.com".to_owned()],
        ..Read::default()
    };
    let answered = || Answered::of(&mail(Way::In), &read, OURS);
    let to_all = answered().letter(OURS, true, "Paid.".to_owned(), Vec::new());
    assert_eq!((to_all.to, to_all.cc), (vec![desk.clone()], vec![jun]));
    assert_eq!(to_all.subject, "Re: Invoice");
    assert_eq!(to_all.answers.as_deref(), Some("b2@example.com"));
    assert_eq!(to_all.refers, ["a1@example.com", "b2@example.com"]);
    let to_one = answered().letter(OURS, false, "Paid.".to_owned(), Vec::new());
    assert_eq!((to_one.to, to_one.cc), (vec![desk], Vec::new()));
}
