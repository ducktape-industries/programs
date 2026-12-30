//! An account's encryption key by commands alone: which computers have it, and how one gets it.
use super::paper::{makes_words, recovers};
use super::*;
use crate::cli::key::listed;
use crate::paper::Paper;

/// The account's first key, which has no label and stands second as identity orders keys, by their
/// bytes, and what `joins` calls the next.
const LAPTOPS: &str = "Device 2";
const JOINED: &str = "Phone";

const HAS: &str = "has the key";
const WAITS: &str = "waits for a device that has the key";
const UNOPENED: &str =
    "gets the key once the app was opened on it, or `ducktape-sealed key list` run";

impl Computer {
    /// What `ducktape-sealed key list` prints, and with `starts_again` what `key start-again` does.
    fn keys(&self, starts_again: bool) -> Result<String, Stop> {
        let near = self.near(wallet(self.key));
        let person = Person::or_agent(near, self.shelf(), self.takes_over());
        let person = block_on(person)?;
        let stands = match starts_again {
            true => block_on(person.starts_its_key_again())?,
            false => block_on(person.enters_for_its_key())?,
        };
        let devices = block_on(person.lists_devices())?;
        Ok(listed(&devices, (&person.for_key.key, stands)))
    }

    pub(super) fn looks_at_its_key(&self) -> String {
        self.keys(false).unwrap()
    }

    pub(super) fn starts_its_key_again(&self) -> String {
        self.keys(true).unwrap()
    }
}

/// The lines for devices by name, each as it stands, where the marked one is this computer.
fn lines<const N: usize>(devices: [(&str, &str, bool); N]) -> String {
    let line = |(name, state, is_here): (&str, &str, bool)| {
        let mark = if is_here { "\tthis computer" } else { "" };
        format!("{name}\t{state}{mark}\n")
    };
    devices.map(line).concat()
}

/// Ada at a laptop that has her key, and at a tablet that is on her account and has not asked for it.
fn at_two() -> (Rc<MockChain>, Computer, Computer) {
    let chain = network();
    let laptop = Computer::new(&chain, LAPTOP);
    laptop.looks_at_its_key();
    joins(&chain, (ADA, LAPTOP), TABLET);
    let tablet = Computer::new(&chain, TABLET);
    (chain, laptop, tablet)
}

#[test]
fn a_computer_gets_the_key_once_one_that_has_it_looks() {
    let (_chain, laptop, tablet) = at_two();
    let before = lines([(JOINED, UNOPENED, false), (LAPTOPS, HAS, true)]);
    assert_eq!(laptop.looks_at_its_key(), before);
    let waits = lines([(JOINED, WAITS, true), (LAPTOPS, HAS, false)]);
    assert_eq!(tablet.looks_at_its_key(), waits);

    let lets_in = lines([(JOINED, HAS, false), (LAPTOPS, HAS, true)]);
    assert_eq!(laptop.looks_at_its_key(), lets_in);
    let is_in = lines([(JOINED, HAS, true), (LAPTOPS, HAS, false)]);
    assert_eq!(tablet.looks_at_its_key(), is_in);
}

#[test]
fn a_new_key_is_made_where_nobody_lets_this_computer_in_and_nowhere_else() {
    let (_chain, laptop, tablet) = at_two();
    let had = laptop.keys(true);
    assert!(matches!(had, Err(Stop::HasItsKey)));

    let made = lines([(JOINED, HAS, true), (LAPTOPS, HAS, false)]);
    assert_eq!(tablet.starts_its_key_again(), made);
    let follows = lines([(JOINED, HAS, false), (LAPTOPS, HAS, true)]);
    assert_eq!(laptop.looks_at_its_key(), follows);
}

#[test]
fn another_apps_place_is_taken_only_where_its_person_says_so() {
    let (_chain, laptop, _) = at_two();
    let mut again = Computer::new(&laptop.chain, LAPTOP);
    assert!(matches!(again.keys(false), Err(Stop::PlaceHeld)));
    let kept = lines([(JOINED, UNOPENED, false), (LAPTOPS, HAS, true)]);
    assert_eq!(laptop.looks_at_its_key(), kept);

    again.again = true;
    assert_eq!(
        again.looks_at_its_key(),
        kept,
        "nobody else is left to wait for"
    );
    assert!(matches!(laptop.keys(false), Err(Stop::PlaceHeld)));
}

#[test]
fn recovery_words_give_a_computer_the_key() {
    let (chain, laptop, tablet) = at_two();
    tablet.looks_at_its_key();
    let (paper, _) = makes_words(&laptop).unwrap();
    let phone = Computer::new(&chain, PHONE);
    recovers(&phone, &paper).unwrap();

    let words_key = Paper::of(&paper).unwrap().signer.public_key();
    let words_stand_before = words_key < wallet(LAPTOP).public_key();
    let laptops = format!("Device {}", 3 + u8::from(words_stand_before));
    let opens = lines([
        (JOINED, HAS, true),
        (JOINED, HAS, false),
        (&laptops, HAS, false),
    ]);
    assert_eq!(phone.looks_at_its_key(), opens);
}

#[test]
fn an_agent_on_a_key_of_its_own_has_one_too() {
    let chain = network();
    agent(&chain, Some(TABLET));
    let has = lines([("workshop", HAS, true)]);
    assert_eq!(Computer::new(&chain, TABLET).looks_at_its_key(), has);
}

#[test]
fn a_network_that_keeps_no_keys_says_so() {
    let chain = network_founded(Founded::WithRoomsAndFoldersAlone);
    let kept = Computer::new(&chain, LAPTOP).keys(false);
    assert!(matches!(kept, Err(Stop::KeepsNoKeys)));
}
