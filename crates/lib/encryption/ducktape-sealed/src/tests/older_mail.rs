//! An address from before its key was at the role `encryption`: its readers' devices made the key and
//! posted it in the mailbox's own sealed conversation, by an account's group of email's own.
use ::mail::sealing::{KEY, public_of};
use conversations_contract::Address;
use conversations_sealed::{Ended, Post, Posted, keep_account};
use email::{Keyring, MailboxKey, PROGRAM, Place, Stamp, Taking};
use email_sealed::{Mailboxes, place};
use encryption_client::Usable;
use mls_view::ready;
use store::Map;

use super::mail::{MAIL, SAYS, comes, network_with_mail, said, with_mail};
use super::paper::{makes_words, recovers};
use super::*;
use crate::hand::{ByHand, InMail};

type OfItsOwn = Mailboxes<ByHand<Near, InMail>>;

/// A mailbox as email keeps it: its address, who reads it, its own last key with who had that by how
/// many devices were gone, and when it was opened.
type Row = (String, Vec<u64>, Option<MailboxKey>, Vec<(u64, u64)>, Stamp);
const MAILBOXES: Map<u64, Row> = Map::new("b/");

const MAILBOX: u64 = 1;
const SECRET: [u8; KEY] = [6; KEY];

impl Computer {
    fn stood_in_its_mail(&self) {
        let person = self.person().unwrap();
        let hand = &person.mail;
        let stands = async {
            let held = ready(hand, &person.mailboxes, person.account).await?;
            keep_account::<OfItsOwn>(hand, &held, &hand.key, true).await
        };
        assert_eq!(block_on(stands).unwrap(), Ended::Within);
    }

    fn made_its_own_key(&self) {
        let person = self.person().unwrap();
        let hand = &person.mail;
        let ring = Keyring {
            mailbox: MAILBOX,
            secrets: [(1, SECRET)].into(),
        };
        let post = Post {
            at: Address::of(email::resource(PROGRAM, MAILBOX)),
            message_id: "key-1".into(),
            blocks: ring.blocks(),
            in_timeline: false,
            files: Vec::new(),
        };
        let posted = async {
            let held = ready(hand, &person.mailboxes, person.account).await?;
            let ended = keep_account::<OfItsOwn>(hand, &held, &hand.key, true).await?;
            assert_eq!(ended, Ended::Within);
            let at = place(MAILBOX);
            conversations_sealed::seal_room::<OfItsOwn>(hand, &held, &at).await?;
            conversations_sealed::post::<OfItsOwn>(hand, &held, &at, false, post).await
        };
        let Posted::Sent(sent) = block_on(posted).unwrap() else {
            panic!("a mailbox's conversation seats no two");
        };
        sent.taken().unwrap();
        self.chain.had_its_own_key(person.account);
    }
}

trait Older {
    fn had_its_own_key(&self, of: u64);
}

impl Older for MockChain {
    fn had_its_own_key(&self, of: u64) {
        let host = self.host(PROGRAM);
        let ctx = host.exec(MockHost::env(PROGRAM));
        let mut row = MAILBOXES.get(&ctx, &MAILBOX).unwrap().unwrap();
        row.2 = Some(MailboxKey {
            n: 1,
            public: public_of(SECRET),
            post: 1,
            generation: 0,
            epoch: 1,
            by: of,
        });
        row.3 = vec![(of, 0)];
        MAILBOXES.put(&ctx, &MAILBOX, &row);
    }
}

fn taking(chain: &MockChain) -> (Taking, bool) {
    let row = super::mail::mailbox(chain);
    (row.taking, row.under.0.is_some())
}

#[test]
fn mail_from_before_opens_for_every_reader_once_one_computer_ran() {
    let chain = network_with_mail(vec![ADA, BO]);
    let (ada, bo) = (Computer::new(&chain, LAPTOP), Computer::new(&chain, DESK));
    ada.made_its_own_key();
    assert_eq!(
        taking(&chain),
        (Taking::Mail, false),
        "mail goes on as before"
    );
    comes(&chain, 1, MAIL, Place::default());

    for computer in [&ada, &bo, &ada] {
        computer.keeps_keys().unwrap();
    }
    assert_eq!(taking(&chain), (Taking::Mail, true));
    comes(&chain, 2, MAIL, Place::default());
    for (reader, thread) in [(&ada, 1), (&ada, 2), (&bo, 1), (&bo, 2)] {
        assert_eq!(said(&reader.talk(thread).unwrap()), [Some(SAYS)]);
    }

    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    phone.talk(2).unwrap();
    ada.keeps_keys().unwrap();
    for thread in [1, 2] {
        assert_eq!(said(&phone.talk(thread).unwrap()), [Some(SAYS)]);
    }
}

#[test]
fn words_made_before_open_the_older_mail_where_no_device_is_left() {
    let chain = network_with_mail(vec![ADA]);
    let ada = Computer::new(&chain, LAPTOP);
    ada.made_its_own_key();
    comes(&chain, 1, MAIL, Place::default());
    let (words, _) = makes_words(&ada).unwrap();
    ada.stood_in_its_mail();
    drop(ada);

    let phone = Computer::new(&chain, PHONE);
    recovers(&phone, &words).unwrap();
    assert_eq!(said(&phone.talk(1).unwrap()), [Some(SAYS)]);
    comes(&chain, 2, MAIL, Place::default());
    assert_eq!(said(&phone.talk(2).unwrap()), [Some(SAYS)]);
}

#[test]
fn mail_opens_by_the_address_own_key_where_nobody_has_the_role() {
    let chain = with_mail(network_founded(Founded::BeforeEncryption), vec![ADA, BO]);
    let ada = Computer::new(&chain, LAPTOP);
    ada.made_its_own_key();
    comes(&chain, 1, MAIL, Place::default());
    assert_eq!(said(&ada.talk(1).unwrap()), [Some(SAYS)]);
    {
        let person = ada.person().unwrap();
        let answer = person.answer(1, false, "In your account.".into(), Vec::new());
        block_on(answer).unwrap();
    }
    assert_eq!(ada.talk(1).unwrap().mails.len(), 2);
    let bo = Computer::new(&chain, DESK).keeps_keys().unwrap();
    assert_eq!(bo[0].key, Usable::Later, "nobody handed Bo a key");

    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    assert_eq!(said(&phone.talk(1).unwrap()), [None, None]);
    ada.talk(1).unwrap();
    assert_eq!(said(&phone.talk(1).unwrap())[0], Some(SAYS));
}
