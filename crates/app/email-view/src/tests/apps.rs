//! A letter an app had sent, as its readers find it: `Bookings` asks for it as any app of a network does, and
//! the test is the carrier that fills in the words a person approved.
use super::*;
use awaits_role::CallBrought;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use email_contract::{Filling, Person, SealedWith, ToWrite, Writing};
use mail::sealing::{SLIP_RANDOM, slip};
use program::{Awaiting, Ctx, Program, QueryCtx};

const GUEST: &str = "mina@example.com";

pub(super) struct Bookings;

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Booked {
    Mails(email_trait::Letter),
    Came(CallBrought),
}

impl Program for Bookings {
    const NAME: &'static str = BOOKINGS;
    type Op = Booked;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), program::Error> {
        Ok(())
    }
}

impl Awaiting for Bookings {
    async fn execute(ctx: Ctx, booked: Booked) -> Result<(), program::Error> {
        match booked {
            Booked::Mails(letter) => {
                email_trait::send(&ctx, letter, CallBrought::to_op(Booked::Came)).await
            }
            Booked::Came(_) => Ok(()),
        }
    }
}

impl Desk {
    /// The app has a guest mailed that their table is booked, as the device they booked on sealed it.
    fn books(&mut self) {
        let blank = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let filling = Filling {
            app: BOOKINGS.to_owned(),
            words: booked().name,
            to: GUEST.to_owned(),
            blanks: vec![blank("guest", "Mina Park"), blank("day", "12 January")],
        };
        let with = SealedWith {
            network: self.net.chain_id().into_bytes(),
            program: PROGRAM.to_owned(),
            address: ADDRESS.to_owned(),
            mailbox: 1,
            under: self.mailbox().under.0.unwrap(),
            opens: public_of(CARRIER),
        };
        let slip = slip(&with, &filling, &[7; SLIP_RANDOM]).unwrap();
        let mails = Booked::Mails(email_trait::Letter {
            from: ADDRESS.to_owned(),
            words: filling.words,
            sealed: abi::encode(&slip),
        });
        self.net.submit(self.net.me(), BOOKINGS, &mails).unwrap();
        self.is_written(slip.id);
    }

    /// The carrier fills in the letter it was told of, and says so.
    fn is_written(&mut self, id: [u8; 32]) {
        let ToWrite {
            network,
            program,
            address,
            words,
            slip,
            ..
        } = match self.ask(Query::ToWrite { mailbox: 1, id }) {
            Reply::ToWrite(Some(letter)) => letter.read().unwrap(),
            other => panic!("{other:?}"),
        };
        let kept = Kept {
            network: &network,
            program: &program,
            address: &address,
            mail: id,
        };
        let content = kept.unwrap(CARRIER, What::ToCarrier, &slip.to_carrier);
        let content = content.unwrap();
        let filling = kept.open(&content, What::Filling, &slip.filling).unwrap();
        let filling: Filling = abi::decode(&filling).unwrap();
        let said = words.filled(&filling.blanks).unwrap();
        let letter = Letter {
            from: Person {
                name: words.sender,
                address: address.clone(),
            },
            to: vec![Person {
                name: String::new(),
                address: filling.to,
            }],
            cc: Vec::new(),
            subject: said.subject,
            text: said.text,
            answers: None,
            refers: Vec::new(),
            files: Vec::new(),
        };
        let shown = mail::reading::written_here(&letter);
        let key = (slip.key, slip.content);
        let made = kept.under(content, key, &shown, abi::encode(&letter));
        let made = made.unwrap();
        for part in made.parts {
            self.net.put_blob(BODY, part).unwrap();
        }
        let how = Writing::Written {
            envelope: made.sealed.envelope,
            body: made.sealed.body,
            size: made.sealed.size,
        };
        let wrote = Said::Wrote {
            mailbox: 1,
            id,
            how,
        };
        // no block passes before this one: the network has no computer for the carrier, and a block later
        // email would hold the letter as not written
        let wrote = signed(&self.net, wrote);
        self.net.submit(self.net.me(), PROGRAM, &wrote).unwrap();
        self.settles();
    }
}

#[test]
fn a_letter_an_app_sent_lies_in_the_archive_under_the_apps_name() {
    let mut desk = Desk::with_an_address();
    approves(&mut desk, booked());
    desk.books();
    desk.goes("1");
    assert!(!desk.cx.has_text("Your table on 12 January"));
    desk.goes("1/archive");
    desk.sees("Your table on 12 January");
    let first_words = "Hello Mina Park, we keep it for you.";
    desk.sees(&words::written_by("Bookings", first_words));
    desk.clicks("thread-1");
    desk.sees("Bookings as Harbor Bistro");
    desk.sees("Hello Mina Park,\nwe keep it for you.");
}
