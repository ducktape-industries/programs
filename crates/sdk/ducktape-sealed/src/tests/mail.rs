//! A person's mail by commands alone. The test is the mail server outside: it seals what comes and
//! opens what goes.
use std::collections::BTreeSet;

use ::mail::sealing::{KEY, Kept, RANDOM, To, public_of};
use email::{
    BODY, Blank, Carrier, File, Filling, Letter, Mail, MailId, Mailbox, NotFilled, Op, Outcome,
    PROGRAM, Place, Query, Reply, Said, Sender, Signed, Standing, Statement, Taking, ThreadId, Way,
    What, Wording,
};
use email_sealed::{Unread, Unsealed};
use encryption_client::Usable;

use super::paper::{makes_words, recovers};
use super::rooms::{talking_on, words};
use super::*;
use crate::mail::{Address, Asked, Listed, New, Talk};

const ADDRESS: &str = "support@example.org";
/// An ending, and an address that has it.
const ENDING: &str = "+orders@example.org";
const MINAS: &str = "mina+orders@example.org";
const CARRIER: [u8; KEY] = [9; KEY];
pub(super) const MAIL: &str = "From: Mina Park <mina@example.com>\r\n\
    To: support@example.org\r\n\
    Subject: Invoice for December\r\n\
    Message-ID: <a1@example.com>\r\n\
    Date: Sun, 27 Dec 2026 09:00:00 +0000\r\n\
    \r\n\
    Hello,\r\n\
    Where do I find my invoice?\r\n";
pub(super) const SAYS: &str = "Hello,\nWhere do I find my invoice?";

pub(super) fn network_with_mail(readers: Vec<u64>) -> Rc<MockChain> {
    with_mail(network(), readers)
}

pub(super) fn with_mail(chain: Rc<MockChain>, readers: Vec<u64>) -> Rc<MockChain> {
    let vote = || Origin::Program("valset".into());
    let owners = ownership::Op::CreateGroup {
        name: "Owners".into(),
        manager: ownership::Party::Vote,
        members: vec![ADA],
    };
    let group = chain.submit(vote(), ownership::PROGRAM, &owners).unwrap();
    let group = abi::decode(&group).unwrap();
    let named = ownership::Op::NameOwners { group };
    chain.submit(vote(), ownership::PROGRAM, &named).unwrap();
    let carrier = Carrier {
        domain: "example.org".into(),
        service: "example-mail".into(),
        signs: [1; 32],
        opens: public_of(CARRIER),
    };
    let address = ADDRESS.into();
    for op in [Op::Connect { carrier }, Op::Open { address, readers }] {
        chain.submit(signed(LAPTOP), PROGRAM, &op).unwrap();
    }
    chain
}

fn reads(chain: &MockChain, by: &[u8], readers: Vec<u64>) {
    let op = Op::SetReaders {
        mailbox: 1,
        readers,
    };
    chain.submit(signed(by), PROGRAM, &op).unwrap();
}

pub(super) fn mailbox(chain: &MockChain) -> Mailbox {
    found(chain, Query::Mailbox { mailbox: 1 })
}

fn version(chain: &MockChain) -> u32 {
    mailbox(chain).under.0.unwrap().version
}

fn found(chain: &MockChain, mailbox: Query) -> Mailbox {
    match chain.query(PROGRAM, &mailbox).unwrap() {
        Reply::Mailbox(Some(mailbox)) => mailbox.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn kept(address: &str, id: [u8; 32]) -> Kept<'_> {
    Kept {
        network: NETWORK.as_bytes(),
        program: PROGRAM,
        address,
        mail: id,
    }
}

fn says(chain: &MockChain, said: Said) {
    let statement = Statement {
        network: NETWORK.into(),
        program: PROGRAM.into(),
        said,
    };
    let signature = vec![1; 64];
    let statement = abi::encode(&statement);
    let said = Op::Said {
        signed: Signed {
            statement,
            signature,
        },
    };
    chain.submit(signed(DESK), PROGRAM, &said).unwrap();
}

pub(super) fn comes(chain: &MockChain, id: u8, raw: &str, place: Place) {
    comes_to(chain, ADDRESS, (id, raw), place);
}

fn comes_to(chain: &MockChain, address: &str, (id, raw): (u8, &str), place: Place) {
    let address = address.to_owned();
    let taker = Query::Takes {
        address: address.clone(),
    };
    let taker = found(chain, taker);
    let to = match (&taker.under.0, &taker.key) {
        (Some(under), _) => To::Under {
            mailbox: taker.home(),
            under,
        },
        (None, Some(key)) => To::Mailbox {
            key: key.n,
            public: &key.public,
        },
        (None, None) => panic!("the address has a key"),
    };
    let read = ::mail::reading::read(raw.as_bytes()).unwrap();
    let envelope = ::mail::reading::envelope(&read, Sender::NotConfirmed);
    let body = raw.as_bytes().to_vec();
    let made = kept(&address, [id; 32]).mail(to, &envelope, body, &[id; RANDOM]);
    let made = made.unwrap();
    for part in made.parts {
        chain.put_blob(BODY, part).unwrap();
    }
    let came = Said::CameTo {
        address,
        sealed: made.sealed,
        place,
    };
    says(chain, came);
}

fn mail(chain: &MockChain, mail: MailId) -> Mail {
    match chain.query(PROGRAM, &Query::Mail { mail }).unwrap() {
        Reply::Mail(Some(mail)) => mail.read().unwrap(),
        other => panic!("{other:?}"),
    }
}

fn handed(chain: &MockChain, letter: MailId) -> Letter {
    let mail = mail(chain, letter);
    let Way::Out { to_carrier, .. } = &mail.way else {
        panic!("a letter goes out");
    };
    let mailbox = mail.mailbox;
    let from = found(chain, Query::Mailbox { mailbox });
    let kept = kept(&from.address, mail.sealed.id);
    let content = kept.unwrap(CARRIER, What::ToCarrier, to_carrier).unwrap();
    let host = chain.host(PROGRAM);
    let body = |part: &BlobId| host.borrow().blobs[part].body.clone();
    let parts: Vec<Vec<u8>> = mail.sealed.body.iter().map(body).collect();
    abi::decode(&kept.body(&content, &parts).unwrap()).unwrap()
}

impl Computer {
    pub(super) fn keeps_keys(&self) -> Result<Vec<Address>, Stop> {
        let kept = block_on(self.person()?.keeps_keys());
        a_moved_key_is_heard_of(&self.chain);
        kept
    }

    fn addresses(&self) -> Vec<Address> {
        let person = self.person().unwrap();
        block_on(async { person.opens_each(person.addresses().await?).await }).unwrap()
    }

    fn threads(&self) -> Result<Vec<Listed>, Stop> {
        self.threads_at("Support@Example.org")
    }

    fn threads_at(&self, address: &str) -> Result<Vec<Listed>, Stop> {
        let asked = Asked {
            archived: false,
            limit: 20,
        };
        block_on(self.person()?.threads(address, &asked))
    }

    pub(super) fn talk(&self, thread: ThreadId) -> Result<Talk, Stop> {
        block_on(self.person()?.talk(thread))
    }

    fn answer(&self, mail: MailId, text: &str) -> Result<ThreadId, Stop> {
        let person = self.person()?;
        block_on(person.answer(mail, false, text.into(), Vec::new()))
    }

    fn write(&self, text: &str, files: Vec<File>) -> Result<ThreadId, Stop> {
        let new = New {
            to: vec![
                "Mina Park <mina@example.com>".into(),
                "jun@example.com".into(),
            ],
            subject: "Your invoice".into(),
            text: text.into(),
            files,
        };
        block_on(self.person()?.write(ADDRESS, new))
    }
}

pub(super) fn said(talk: &Talk) -> Vec<Option<&str>> {
    let words = talk.mails.iter().map(|opened| opened.read.as_ref().ok());
    words
        .map(|read| read.map(|read| read.text.trim_end()))
        .collect()
}

#[test]
fn an_address_takes_mail_that_is_read_and_answered_by_commands_alone() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    let listed = block_on(ada.person().unwrap().addresses()).unwrap();
    let taking: Vec<Taking> = listed.iter().map(|mailbox| mailbox.taking).collect();
    assert_eq!(taking, [Taking::NotYet]);
    let kept = ada.keeps_keys().unwrap();
    assert_eq!((kept.len(), &kept[0].key), (1, &Usable::Now(1)));
    assert_eq!(kept[0].mailbox.taking, Taking::Mail);

    comes(&chain, 1, MAIL, Place::default());
    let listed = ada.threads().unwrap();
    let subject = |listed: &Listed| listed.envelope.as_ref().unwrap().subject.clone();
    let subjects: Vec<String> = listed.iter().map(subject).collect();
    assert_eq!(subjects, ["Invoice for December"]);
    assert!(listed[0].thread.unread());
    let talk = ada.talk(1).unwrap();
    assert_eq!(said(&talk), [Some(SAYS)]);
    block_on(ada.person().unwrap().saw(&talk));
    assert!(!ada.threads().unwrap()[0].thread.unread());

    ada.answer(1, "Under your account.").unwrap();
    let talk = ada.talk(1).unwrap();
    assert_eq!(said(&talk), [Some(SAYS), Some("Under your account.")]);
    assert_eq!(talk.mails[1].by.as_deref(), Some("Ada"));
    let letter = handed(&chain, talk.mails[1].mail.id);
    assert_eq!(letter.to[0].address, "mina@example.com");
    assert_eq!(letter.subject, "Re: Invoice for December");
    assert_eq!(letter.answers.as_deref(), Some("a1@example.com"));
}

#[test]
fn an_address_under_an_ending_is_listed_read_and_answered_by_commands_alone() {
    let chain = network_with_mail(vec![ADA]);
    let (address, readers) = (ENDING.into(), vec![ADA]);
    let ending = Op::Open { address, readers };
    chain.submit(signed(LAPTOP), PROGRAM, &ending).unwrap();
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps_keys().unwrap();
    let under = |at: usize| {
        let person = ada.person().unwrap();
        let addresses = block_on(person.addresses()).unwrap();
        let names = block_on(person.under(&addresses[at])).unwrap();
        let names = names.into_iter().map(|name| name.address);
        names.collect::<Vec<_>>()
    };
    assert_eq!((under(0), under(1)), (vec![], vec![]));
    assert!(matches!(ada.threads_at(MINAS), Err(Stop::NoSuchAddress(_))));

    comes_to(&chain, MINAS, (1, MAIL), Place::default());
    assert_eq!((under(0), under(1)), (vec![], vec![MINAS.to_owned()]));
    for asked in [MINAS, ENDING] {
        let [listed] = ada.threads_at(asked).unwrap().try_into().ok().unwrap();
        assert_eq!(listed.thread.address.0, MINAS);
        assert_eq!(listed.envelope.unwrap().subject, "Invoice for December");
    }
    ada.answer(1, "Under your account.").unwrap();
    let talk = ada.talk(1).unwrap();
    assert_eq!(said(&talk), [Some(SAYS), Some("Under your account.")]);
    let letter = handed(&chain, talk.mails[1].mail.id);
    assert_eq!(letter.from.address, MINAS);
}

#[test]
fn an_answer_goes_to_whoever_wrote_the_mail_it_names_though_another_came_after() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    let in_the_thread = Place {
        thread: Some(1),
        ..Place::default()
    };
    let from_jun = MAIL.replace("Mina Park <mina@", "Jun Lee <jun@");
    comes(&chain, 2, &from_jun, in_the_thread);
    assert_eq!(ada.answer(1, "Under your account.").unwrap(), 1);
    let talk = ada.talk(1).unwrap();
    assert_eq!(talk.mails.len(), 3);
    let letter = handed(&chain, talk.mails[2].mail.id);
    let to: Vec<&str> = letter.to.iter().map(|to| to.address.as_str()).collect();
    assert_eq!(to, ["mina@example.com"]);
    assert!(matches!(
        ada.answer(9, "To nobody."),
        Err(Stop::NoSuchMail(9))
    ));
}

#[test]
fn a_new_letter_goes_with_its_files_and_begins_a_thread() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    let file = File {
        name: "invoice.pdf".into(),
        content_type: "application/pdf".into(),
        bytes: b"%PDF".to_vec(),
    };
    assert!(matches!(
        ada.write(" ", Vec::new()),
        Err(Stop::NothingToSay)
    ));
    let thread = ada.write("Here it is.", vec![file.clone()]).unwrap();
    let letter = handed(&chain, thread);
    let to: Vec<&str> = letter.to.iter().map(|to| to.address.as_str()).collect();
    assert_eq!(to, ["mina@example.com", "jun@example.com"]);
    assert_eq!(letter.from.address, ADDRESS);
    assert_eq!(letter.files, [file]);
    let of = |number| block_on(ada.person().unwrap().file(thread, number));
    assert_eq!(of(1).unwrap(), b"%PDF");
    for number in [0, 2] {
        assert!(matches!(of(number), Err(Stop::NoSuchFile { .. })));
    }

    let body = mail(&chain, thread).sealed.body;
    assert!(body.iter().all(|part| chain.keeps_blob(part)));
    let delete = Op::Delete { thread };
    (chain.submit(signed(LAPTOP), PROGRAM, &delete)).unwrap();
    assert!(!body.iter().any(|part| chain.keeps_blob(part)));
}

#[test]
fn the_key_owed_after_a_reader_left_is_made_by_a_command_and_the_mail_before_still_opens() {
    let chain = network_with_mail(vec![ADA, BO]);
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    ada.keeps_keys().unwrap();
    bo.keeps_keys().unwrap();
    ada.keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    assert_eq!(said(&bo.talk(1).unwrap()), [Some(SAYS)]);

    reads(&chain, LAPTOP, vec![ADA]);
    assert_eq!(mailbox(&chain).taking, Taking::NewKeyOwed);
    assert!(matches!(bo.talk(1), Err(Stop::NotYourAddress(_))));
    let kept = ada.keeps_keys().unwrap();
    assert_eq!(kept[0].mailbox.taking, Taking::Mail);
    assert_eq!(version(&chain), 2);
    comes(&chain, 2, MAIL, Place::default());
    for thread in [1, 2] {
        assert_eq!(said(&ada.talk(thread).unwrap()), [Some(SAYS)]);
    }
}

#[test]
fn mail_opens_by_whichever_program_has_the_role() {
    let chain = with_mail(
        network_founded(Founded::WithEncryptionOfAnotherName),
        vec![ADA, BO],
    );
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    for computer in [&ada, &bo, &ada] {
        computer.keeps_keys().unwrap();
    }
    comes(&chain, 1, MAIL, Place::default());
    for reader in [&ada, &bo] {
        assert_eq!(said(&reader.talk(1).unwrap()), [Some(SAYS)]);
    }
}

#[test]
fn a_new_key_where_no_device_of_hers_is_left_opens_what_comes_and_nothing_before() {
    let chain = network_with_mail(vec![ADA]);
    Computer::new(&chain, LAPTOP).keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    let waits = phone.keeps_keys().unwrap();
    assert_eq!(waits[0].key, Usable::With(BTreeSet::from([1])));
    assert_eq!(
        version(&chain),
        1,
        "the key of the address stands meanwhile"
    );

    phone.starts_its_key_again();
    a_moved_key_is_heard_of(&chain);
    phone.keeps_keys().unwrap();
    comes(&chain, 2, MAIL, Place::default());
    assert_eq!(said(&phone.talk(2).unwrap()), [Some(SAYS)]);
    assert_eq!(said(&phone.talk(1).unwrap()), [None]);

    reads(&chain, PHONE, vec![ADA, BO]);
    let bo = Computer::new(&chain, DESK);
    for computer in [&bo, &phone] {
        computer.keeps_keys().unwrap();
    }
    assert_eq!(said(&bo.talk(2).unwrap()), [Some(SAYS)]);
    assert_eq!(said(&bo.talk(1).unwrap()), [None]);
}

fn a_broken_client_makes_the_next_key(chain: &MockChain) {
    let next = encryption::Op::NewKey {
        thing: encryption::Resource::new(PROGRAM, email::MAILBOX, "1"),
        over: Some(1),
        public: encryption::Public {
            scheme: encryption::SCHEME.into(),
            key: vec![3; encryption::PUBLIC],
        },
        copies: vec![encryption::KeyCopy {
            account: ADA,
            under: 1,
            sealed: vec![3; encryption::COPY],
        }],
        back: None,
    };
    let sent = chain.submit(signed(LAPTOP), encryption::PROGRAM, &next);
    sent.unwrap();
}

#[test]
fn a_key_its_only_reader_cannot_open_is_followed_by_one_her_computer_makes() {
    let chain = network_with_mail(vec![ADA, BO]);
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    for computer in [&ada, &bo, &ada] {
        computer.keeps_keys().unwrap();
    }
    comes(&chain, 1, MAIL, Place::default());
    reads(&chain, LAPTOP, vec![ADA]);
    a_broken_client_makes_the_next_key(&chain);
    assert_eq!(version(&chain), 2);
    ada.keeps_keys().unwrap();
    assert_eq!(version(&chain), 3);
    comes(&chain, 2, MAIL, Place::default());
    for thread in [1, 2] {
        assert_eq!(said(&ada.talk(thread).unwrap()), [Some(SAYS)]);
    }
}

#[test]
fn a_computer_added_later_opens_the_mail_before_it_once_another_lets_it_in() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    let shut = phone.talk(1).unwrap();
    assert!(matches!(shut.mails[0].read, Err(Unread::Shut)));
    let why = crate::stop::shut_by(&phone.addresses()[0].key).unwrap();
    let waits = "another device of yours has your encryption key";
    assert!(why.starts_with(waits), "{why}");
    block_on(phone.person().unwrap().saw(&shut));
    ada.keeps_keys().unwrap();
    let listed = phone.threads().unwrap();
    assert!(listed[0].thread.unread(), "it was not shown to her yet");
    assert_eq!(said(&phone.talk(1).unwrap()), [Some(SAYS)]);
    phone.answer(1, "From my phone.").unwrap();
    let both = [Some(SAYS), Some("From my phone.")];
    assert_eq!(said(&ada.talk(1).unwrap()), both);
}

fn starts(chain: &MockChain) -> Option<u64> {
    let asked = mls::Query::Group { account: ADA };
    match chain.query(mls::PROGRAM, &asked).unwrap() {
        mls::Reply::Group(group) => group.seats.map(|seats| seats.generation),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_computer_that_asks_for_the_keys_before_it_is_let_in_puts_no_other_out() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    let founded = starts(&chain);
    assert!(founded.is_some());
    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    phone.keeps_keys().unwrap();
    assert_eq!(said(&phone.talk(1).unwrap()), [None]);
    let letter = phone.write("From my phone.", Vec::new()).unwrap();
    assert_eq!(handed(&chain, letter).text, "From my phone.");
    assert_eq!(said(&phone.talk(letter).unwrap()), [None]);
    ada.keeps_keys().unwrap();
    for computer in [&phone, &ada] {
        assert_eq!(said(&computer.talk(1).unwrap()), [Some(SAYS)]);
        let read = computer.talk(letter).unwrap();
        assert_eq!(said(&read), [Some("From my phone.")]);
    }
    assert_eq!(starts(&chain), founded, "nobody started it anew");
}

#[test]
fn a_letter_a_reader_left_under_goes_by_itself_under_the_key_they_never_get() {
    let chain = network_with_mail(vec![ADA, BO]);
    let (mut ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    for computer in [&ada, &bo, &ada] {
        computer.keeps_keys().unwrap();
    }
    ada.loses = Loses::BoBefore(Sends::Letter);
    let thread = ada.write("Here it is.", Vec::new()).unwrap();
    assert_eq!(handed(&chain, thread).text, "Here it is.");
    assert_eq!(mail(&chain, thread).sealed.key, 2);
}

#[test]
fn a_letter_written_once_a_reader_left_goes_under_the_next_key() {
    let chain = network_with_mail(vec![ADA, BO]);
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    for computer in [&ada, &bo, &ada] {
        computer.keeps_keys().unwrap();
    }
    reads(&chain, LAPTOP, vec![ADA]);
    moves_on(&chain);
    moves_on(&chain);
    let thread = ada.write("Here it is.", Vec::new()).unwrap();
    assert_eq!(handed(&chain, thread).text, "Here it is.");
    assert_eq!(mail(&chain, thread).sealed.key, 2);
}

#[test]
fn a_letter_whose_answer_was_lost_is_looked_for_and_never_said_not_to_have_gone() {
    let chain = network_with_mail(vec![ADA]);
    let mut ada = Computer::new(&chain, LAPTOP);
    ada.loses = Loses::TheAnswerTo(Sends::Letter);
    let thread = ada.write("Here it is.", Vec::new()).unwrap();
    assert_eq!(handed(&chain, thread).text, "Here it is.");
    ada.loses = Loses::TheOp(Sends::Letter);
    let lost = ada.write("And the other one.", Vec::new());
    assert!(matches!(lost, Err(Stop::LetterMayHaveGone(_))));
}

#[test]
fn a_letter_that_did_not_go_is_sent_once_more_and_one_on_its_way_is_left_to_go() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    let thread = ada.write("Here it is.", Vec::new()).unwrap();
    let again = || block_on(ada.person().unwrap().sends_again(thread));
    let is_left_to_go = || {
        let refused = again();
        matches!(refused, Err(Stop::Unsealed(Unsealed::OnItsWay)))
    };
    assert!(is_left_to_go(), "it waits for the mail server");
    let attempt = 1;
    says(
        &chain,
        Said::Took {
            mail: thread,
            attempt,
        },
    );
    assert!(is_left_to_go(), "the mail server is sending it");
    let how = Outcome::NotOpened;
    says(
        &chain,
        Said::Went {
            mail: thread,
            attempt,
            how,
        },
    );
    let before = mail(&chain, thread).way;
    assert_eq!(again().unwrap(), thread);
    let Way::Out {
        attempt, standing, ..
    } = &mail(&chain, thread).way
    else {
        panic!("a letter goes out");
    };
    assert_eq!((*attempt, standing), (2, &Standing::Waiting));
    assert_ne!(mail(&chain, thread).way, before);
    assert_eq!(handed(&chain, thread).text, "Here it is.");
}

#[test]
fn an_address_is_read_by_its_readers_alone() {
    let chain = network_with_mail(vec![ADA]);
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    ada.keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    assert_eq!(bo.keeps_keys().unwrap().len(), 0);
    assert!(matches!(bo.threads(), Err(Stop::NotYourAddress(_))));
    assert!(matches!(bo.talk(1), Err(Stop::NotYourAddress(_))));
    assert!(matches!(ada.talk(7), Err(Stop::NoSuchThread(7))));
    let asked = Asked {
        archived: false,
        limit: 20,
    };
    let nowhere = ada.person().unwrap();
    let nowhere = block_on(nowhere.threads("nobody@example.org", &asked));
    assert!(matches!(nowhere, Err(Stop::NoSuchAddress(_))));
}

#[test]
fn one_computer_keeps_its_rooms_and_its_mail_apart() {
    let (chain, ada, bo) = talking_on(network_with_mail(vec![ADA, BO]));
    ada.keeps_keys().unwrap();
    bo.keeps_keys().unwrap();
    ada.keeps_keys().unwrap();
    comes(&chain, 1, MAIL, Place::default());
    bo.post("1", "Mina wrote").unwrap();
    let talked = words(["See you at 9", "On my way", "Mina wrote"]);
    assert_eq!(ada.read("2").unwrap(), talked);
    assert_eq!(said(&bo.talk(1).unwrap()), [Some(SAYS)]);
}

#[test]
fn recovery_words_open_the_mail_before_them_where_no_device_is_left() {
    let (chain, ada, _bo) = talking_on(network_with_mail(vec![ADA]));
    let (paper, opens) = makes_words(&ada).unwrap();
    assert!(opens, "her messages and the key her mail opens by");
    comes(&chain, 1, MAIL, Place::default());
    drop(ada);

    let phone = Computer::new(&chain, PHONE);
    recovers(&phone, &paper).unwrap();
    assert_eq!(said(&phone.talk(1).unwrap()), [Some(SAYS)]);
    assert_eq!(
        phone.read("2").unwrap(),
        words(["See you at 9", "On my way"])
    );
}

#[test]
fn a_letter_for_an_app_is_sealed_in_words_that_stand_approved_for_it() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    ada.keeps_keys().unwrap();
    let booked = Filling {
        app: chat::PROGRAM.into(),
        words: "Table booked".into(),
        to: "Mina@Example.com ".into(),
        blanks: vec![("day".into(), "Saturday, 2 January".into())],
    };
    let seals = |filling: &Filling| {
        let person = ada.person().unwrap();
        block_on(person.for_an_app(ADDRESS, filling.clone()))
    };
    assert!(matches!(seals(&booked), Err(Stop::NotApproved { .. })));

    let words = Wording {
        name: "Table booked".into(),
        whom: "the guest who booked".into(),
        sender: "Example Table".into(),
        subject: "Your table on {day}".into(),
        text: "See you on {day}.".into(),
        blanks: vec![Blank {
            name: "day".into(),
            most: 40,
            example: "Friday, 1 January".into(),
        }],
    };
    let allowed = Op::AllowApp {
        address: ADDRESS.into(),
        program: chat::PROGRAM.into(),
        words,
        a_day: 50,
    };
    chain.submit(signed(LAPTOP), PROGRAM, &allowed).unwrap();

    let empty = Filling {
        blanks: Vec::new(),
        ..booked.clone()
    };
    let lacks = NotFilled::Lacks {
        blank: "day".into(),
    };
    assert!(matches!(seals(&empty), Err(Stop::NotFilled(how)) if how == lacks));

    let slip = seals(&booked).unwrap();
    assert_eq!(slip.key, version(&chain));
    let kept = kept(ADDRESS, slip.id);
    let content = kept.unwrap(CARRIER, What::ToCarrier, &slip.to_carrier);
    let filling = kept.open(&content.unwrap(), What::Filling, &slip.filling);
    let mina = Filling {
        to: "mina@example.com".into(),
        ..booked
    };
    assert_eq!(abi::decode(&filling.unwrap()), Ok(mina));
}
