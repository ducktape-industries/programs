//! How a named item is told from its thing, that what goes between two programs' code grows only at its
//! end, and who is asked before another program has a text.
use view::Host;
use view::methods::{ConfirmDevice, HostSession, Session, refusal};
use view::testing::TestAnswers;

use crate::device::{Call, Encryption, Error};
use crate::{
    Answering, Ask, CopyState, NOT_ALLOWED, Named, Op, Query, Reply, Resource, Sealed, TRAIT,
    Until, in_thing,
};

const LETTERS: &str = "acme/letters";
const FRIEND: &str = "acme/friend";

/// Encrypts nothing: it says what it was asked, and lets one program in for one letter.
struct Letters;

impl From<Host> for Letters {
    fn from(_: Host) -> Self {
        Letters
    }
}

impl Encryption for Letters {
    const PROGRAM: &'static str = LETTERS;

    async fn encrypt(&self, _: Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
        Ok(Sealed {
            version: 1,
            bytes: plain,
        })
    }

    async fn decrypt(&self, _: Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
        match sealed.version {
            1 => Ok(sealed.bytes),
            _ => Err(Error::KeyBehind),
        }
    }

    async fn comes(&self, _: Resource, version: u32) -> Result<bool, Error> {
        Ok(version > 1)
    }

    async fn lets(&self, who: &str, thing: &Resource) -> Result<bool, Error> {
        match Named::of(thing).thing.id.as_str() {
            "unread" => Err(Error::Failed(error::Error::new(
                refusal::NOT_CONNECTED,
                "no node",
            ))),
            id => Ok((who == FRIEND) & (id == "open")),
        }
    }

    async fn called(&self, thing: &Resource) -> Option<String> {
        (thing.id != "nameless").then(|| format!("letter {}", thing.id))
    }
}

fn letter(id: &str) -> Resource {
    Resource::new(LETTERS, "letter", id)
}

fn decrypt(id: &str) -> (String, Call) {
    let call = Call::Decrypt {
        thing: letter(id),
        sealed: Sealed {
            version: 1,
            bytes: b"dear".to_vec(),
        },
    };
    (TRAIT.to_owned(), call)
}

fn answering(says: bool) -> TestAnswers<Answering<Letters>> {
    let mut letters = TestAnswers::new();
    let session = letters.host().stream::<HostSession>();
    session.hold(Session::default());
    letters.host().handle::<ConfirmDevice>(move |_| Ok(says));
    letters.start();
    letters
}

fn asked_the_person(letters: &TestAnswers<Answering<Letters>>) -> Vec<String> {
    let cards = letters.host().requests::<ConfirmDevice>().into_iter();
    cards.map(|card| card.what).collect()
}

#[test]
fn an_item_is_named_within_its_thing_and_may_hold_slashes_of_its_own() {
    let thing = letter("dm-1-2");
    let named = in_thing(&thing, "21/12/3");
    assert_eq!(named.id, "dm-1-2/21/12/3");
    let parted = Named::of(&named);
    assert_eq!((&parted.thing, parted.item.as_str()), (&thing, "21/12/3"));
    let whole = Named::of(&thing);
    assert_eq!((&whole.thing, whole.item.as_str()), (&thing, ""));
}

#[test]
fn what_the_role_is_asked_keeps_its_tags() {
    assert_eq!(describe::variants::<Op>(), ["Create", "Openers"]);
    let asked = ["Key", "Openers", "-", "Brought"];
    assert_eq!(describe::variants::<Query>(), asked);
    assert_eq!(describe::variants::<Reply>(), asked);
    assert_eq!(
        describe::variants::<CopyState>(),
        ["Opens", "UnderEarlierKey", "NoKey", "NoCopy", "Failed"]
    );
}

#[test]
fn what_goes_between_two_programs_code_only_appends() {
    assert_eq!(
        describe::variants::<Call>(),
        ["Encrypt", "Decrypt", "Comes"]
    );
    assert_eq!(
        describe::variants::<Ask>(),
        ["Encrypt", "Decrypt", "Wait", "Bring", "Brought", "Comes"]
    );
    assert_eq!(describe::variants::<Until>(), ["Next", "Opens"]);
}

#[test]
fn another_program_has_a_text_once_the_person_said_yes_and_none_after_a_no() {
    for says in [true, false] {
        let mut letters = answering(says);
        let ask = letters.ask("acme/clock", &decrypt("7"));
        assert_eq!(asked_the_person(&letters), ["letter 7"]);
        let answer = letters.answer(ask).unwrap();
        match says {
            true => assert_eq!(answer.unwrap(), b"dear"),
            false => assert_eq!(answer.unwrap_err().code, NOT_ALLOWED),
        }
    }
}

#[test]
fn a_thing_its_program_has_no_words_for_is_left_to_the_app_to_name() {
    let mut letters = answering(true);
    letters.ask("acme/clock", &decrypt("nameless"));
    assert_eq!(asked_the_person(&letters), [""]);
}

#[test]
fn nobody_is_asked_for_the_programs_own_code_nor_for_one_it_lets_in() {
    let mut letters = answering(false);
    let own = letters.ask(LETTERS, &decrypt("7"));
    assert!(letters.answer(own).unwrap().is_ok());
    let friend = letters.ask(FRIEND, &decrypt("open/1"));
    assert!(letters.answer(friend).unwrap().is_ok());
    assert!(asked_the_person(&letters).is_empty());
    let elsewhere = letters.ask(FRIEND, &decrypt("7"));
    assert!(letters.answer(elsewhere).unwrap().is_err());
    assert_eq!(asked_the_person(&letters), ["letter 7"]);
}

#[test]
fn a_person_is_asked_nothing_while_nobody_can_say_whom_the_program_lets_in() {
    let mut letters = answering(true);
    let ask = letters.ask(FRIEND, &decrypt("unread/1"));
    let refused = letters.answer(ask).unwrap().unwrap_err();
    assert_eq!(refused.code, refusal::NOT_CONNECTED);
    assert!(asked_the_person(&letters).is_empty());
}

#[test]
fn whether_a_key_comes_is_told_to_whoever_asks_with_no_card() {
    let mut letters = answering(false);
    for (version, comes) in [(1, false), (2, true)] {
        let call = Call::Comes {
            thing: letter("7"),
            version,
        };
        let ask = letters.ask("acme/clock", &(TRAIT.to_owned(), call));
        let answer = letters.answer(ask).unwrap().unwrap();
        assert_eq!(view::methods::decode::<bool>(&answer), Ok(comes));
    }
    assert!(asked_the_person(&letters).is_empty());
}

#[test]
fn encrypting_asks_nobody_and_an_ask_of_another_trait_is_refused() {
    let mut letters = answering(false);
    let call = Call::Encrypt {
        thing: letter("7"),
        plain: b"dear".to_vec(),
    };
    let ask = letters.ask("acme/clock", &(TRAIT.to_owned(), call.clone()));
    assert!(letters.answer(ask).unwrap().is_ok());
    assert!(asked_the_person(&letters).is_empty());
    let other = letters.ask("acme/clock", &("music".to_owned(), call));
    let refused = letters.answer(other).unwrap().unwrap_err();
    assert_eq!(refused.code, refusal::MALFORMED_REQUEST);
}

#[test]
fn a_reason_is_the_same_one_after_it_went_to_another_program() {
    let unreached = error::Error::new("not_connected", "the network did not answer");
    for why in [
        Error::NoKey,
        Error::KeyBehind,
        Error::NotAllowed,
        Error::Damaged,
        Error::AppTooOld,
        Error::Failed(unreached),
    ] {
        assert_eq!(Error::from(error::Error::from(why.clone())), why);
    }
}
