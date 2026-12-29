//! What a terminal shows of another person's words and names.
use abi::open::Later;
use clap::CommandFactory as _;
use conversations_contract::message::Attachment;
use email_contract::{Envelope, File, Mail, Person, Sealed, Sender, Stamp, Standing, Thread, Way};
use mail::reading::Read;

use crate::cli::mail::{listed, opened};
use crate::cli::{Cli, entry, line};
use crate::folders::Entry;
use crate::mail::{Listed, Opened};
use crate::rooms::{Line, Said};
use crate::stop::typed;

fn said(said: Said) -> Line {
    Line {
        seq: 7,
        time: 1_800_000_000_000,
        who: "Bo".into(),
        said,
        files: Vec::new(),
        replies: 0,
    }
}

const OURS: &str = "support@example.org";

fn mail(way: Way) -> Mail {
    Mail {
        id: 7,
        mailbox: 1,
        thread: 5,
        way,
        kept: Stamp {
            height: 1,
            time: 1_800_000_000_000,
        },
        sealed: Sealed {
            id: [0; 32],
            key: 1,
            content: Vec::new(),
            envelope: Vec::new(),
            body: Vec::new(),
            size: 0,
        },
    }
}

fn went(standing: Standing) -> Way {
    Way::Out {
        by: 1,
        attempt: 1,
        standing,
        to_carrier: Vec::new(),
    }
}

fn person(name: &str, address: &str) -> Person {
    Person {
        name: name.into(),
        address: address.into(),
    }
}

fn envelope(from: Person, subject: &str) -> Envelope {
    Envelope {
        from,
        sender: Sender::NotConfirmed,
        to: vec![person("", OURS)],
        subject: subject.into(),
        first_words: "Here it is.".into(),
        files: 0,
    }
}

fn in_a_list(way: Way, envelope: Option<Envelope>) -> Listed {
    let newest = mail(way);
    Listed {
        thread: Thread {
            id: 5,
            mailbox: 1,
            mails: 2,
            archived: false,
            newest_in: Some(newest.id),
            newest,
            seen: None,
            address: Later(OURS.into()),
            within: Later(None),
        },
        envelope,
    }
}

#[test]
fn every_command_reads_its_arguments() {
    Cli::command().debug_assert();
}

#[test]
fn a_message_stands_under_who_said_it_and_when() {
    let shown = line(&said(Said::Words("See you\nat 9".into())));
    assert_eq!(shown, "7 2027-01-15T08:00Z Bo: See you\n    at 9\n");
    let shown = line(&Line {
        replies: 2,
        ..said(Said::Unopened)
    });
    let unopened = "7 2027-01-15T08:00Z Bo: (does not open on this computer)  [2 replies]\n";
    assert_eq!(shown, unopened);
}

#[test]
fn a_file_stands_under_the_words_it_came_with_by_its_number() {
    let file = |name: &str| Attachment {
        path: String::new(),
        snapshot: [0; 32],
        name: name.into(),
        size: 3,
        content_type: String::new(),
    };
    let with_files = |words: &str| Line {
        files: vec![file("map.png"), file("a\nb.txt")],
        ..said(Said::Words(words.into()))
    };
    let shown = line(&with_files("Look"));
    let files = "[file 1: map.png, 3 bytes]\n    [file 2: a\u{fffd}b.txt, 3 bytes]\n";
    assert_eq!(shown, format!("7 2027-01-15T08:00Z Bo: Look\n    {files}"));
    let shown = line(&with_files(""));
    assert_eq!(shown, format!("7 2027-01-15T08:00Z Bo: {files}"));
}

#[test]
fn no_name_or_word_of_another_person_moves_the_terminal() {
    let message = Line {
        who: "B\u{1b}[2Jo".into(),
        ..said(Said::Words("clear\u{1b}]0;x\u{7}".into()))
    };
    let file = Entry {
        path: "/home/1/a\nb\u{1b}[2J".into(),
        size: Some(3),
    };
    let from = || person("Mina\n9\u{1b}[2J", "mina@example.com");
    let newest = in_a_list(Way::In, Some(envelope(from(), "Paid\n\u{1b}[1A")));
    let read = Read {
        from: from(),
        reply_to: vec![person("Bo\u{1b}[2J", "bo@example.com")],
        to: vec![person("Jun\r\n", "jun@example.com")],
        subject: "Paid\n\u{1b}[1A".into(),
        text: "Here it is.\u{1b}]0;x\u{7}".into(),
        files: vec![File {
            name: "a\nb\u{1b}[2J.pdf".into(),
            content_type: "application/pdf".into(),
            bytes: vec![0; 3],
        }],
        ..Read::default()
    };
    let whole = opened(&opened_as(Way::In, read), OURS);
    assert_eq!(whole.lines().count(), 8, "{whole:?}");
    let lines = whole.lines().filter(|line| !line.is_empty());
    let lines = lines.map(str::to_owned);
    let one_line_each = [line(&message), entry(&file), listed(&newest)];
    for shown in one_line_each.into_iter().chain(lines) {
        let moves = |c: char| c.is_control() && !['\n', '\t'].contains(&c);
        assert!(!shown.contains(moves), "{shown:?}");
        assert_eq!(shown.lines().count(), 1);
    }
}

fn opened_as(way: Way, read: Read) -> Opened {
    let from = read.from.clone();
    Opened {
        envelope: Some(envelope(from, &read.subject)),
        mail: mail(way),
        read: Ok(read),
        by: None,
        why: None,
    }
}

#[test]
fn a_list_names_who_wrote_and_whom_a_letter_went_to() {
    let mina = || person("Mina Park", "mina@example.com");
    let came = in_a_list(Way::In, Some(envelope(mina(), "Invoice")));
    let shown = "5\t2027-01-15T08:00Z\tnew\tsupport@example.org\tMina Park <mina@example.com>\t\
                 Invoice: Here it is.\n";
    assert_eq!(listed(&came), shown);
    let sent = Envelope {
        to: vec![mina(), person("", "jun@example.com")],
        ..envelope(person("", OURS), "")
    };
    let mut sent = in_a_list(went(Standing::Waiting), Some(sent));
    sent.thread.seen = sent.thread.newest_in;
    let shown = "5\t2027-01-15T08:00Z\tseen\tsupport@example.org\tto Mina Park <mina@example.com>, \
                 jun@example.com\tHere it is.\n";
    assert_eq!(listed(&sent), shown);
    let shut = "5\t2027-01-15T08:00Z\tnew\tsupport@example.org\t\
                (does not open on this computer)\t\n";
    assert_eq!(listed(&in_a_list(Way::In, None)), shut);
}

#[test]
fn a_mail_says_who_else_has_it_where_an_answer_goes_and_what_was_left_out() {
    let read = Read {
        from: person("Mina Park", "mina@example.com"),
        reply_to: vec![person("", "billing@example.com")],
        to: vec![person("", OURS), person("", "jun@example.com")],
        subject: "Invoice".into(),
        text: "Hello,\nhere it is.\n".into(),
        files: vec![File {
            name: "invoice.pdf".into(),
            content_type: "application/pdf".into(),
            bytes: vec![0; 3],
        }],
        pictures_elsewhere: 2,
        ..Read::default()
    };
    let shown = "7 2027-01-15T08:00Z from Mina Park <mina@example.com>\n    \
                 subject: Invoice\n    \
                 sender: not confirmed, so somebody else may have written it\n    \
                 also sent to: jun@example.com\n    \
                 an answer goes to: billing@example.com\n    \
                 file 1: invoice.pdf (3 bytes)\n    \
                 pictures: 2 left out, since fetching them tells the sender that you read this\n\
                 \n    \
                 Hello,\n    \
                 here it is.\n";
    assert_eq!(opened(&opened_as(Way::In, read), OURS), shown);
}

#[test]
fn a_letter_says_who_wrote_it_and_why_it_did_not_go() {
    let read = || Read {
        from: person("", OURS),
        to: vec![person("", "mina@example.com")],
        subject: "Invoice".into(),
        text: "Here it is.".into(),
        ..Read::default()
    };
    let refused = Opened {
        by: Some("Ada".into()),
        why: Some("no such mailbox\u{1b}[2J".into()),
        ..opened_as(went(Standing::Refused { why: vec![1] }), read())
    };
    let shown = opened(&refused, OURS);
    assert!(shown.starts_with("7 2027-01-15T08:00Z to mina@example.com, written by Ada\n"));
    assert!(shown.contains("it stands: not sent: no such mailbox\u{fffd}[2J\n"));
    let unknown = opened_as(went(Standing::Unknown), read());
    assert!(opened(&unknown, OURS).contains("`ducktape-sealed mail again 7`"));
}

#[test]
fn a_command_that_is_named_takes_a_path_with_spaces_whole() {
    assert_eq!(typed("/home/Ada/plan.md"), "/home/Ada/plan.md");
    let spaced = typed("/home/Ada Park/Bo's list.md");
    assert_eq!(spaced, r"'/home/Ada Park/Bo'\''s list.md'");
}
