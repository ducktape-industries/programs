//! A computer copied with the first one still on: two apps on one key, each with the state it had when
//! the copy was made. With nobody looking they leave each other be, and a press brings one of them in.
use super::*;

/// The computer of `hand` as a copy of it starts, made now.
fn copied(hand: &Hand) -> Hand {
    let copy = Hand::new(&hand.machine.chain, hand.account, hand.machine.key);
    Hand {
        machine: Machine {
            draws: Cell::new(100),
            secrets: Rc::new((*hand.machine.secrets).clone()),
            kept: Rc::new((*hand.machine.kept).clone()),
            ..copy.machine
        },
        ..copy
    }
}

/// The apps go on in turn with nobody looking, each as often as it may have something to do. Answers
/// what they sent in the second half of it, by when each has settled.
fn go_on(hands: [&Hand; 2]) -> Vec<String> {
    let rounds = || {
        for hand in [hands; 5].concat() {
            hand.open_chat();
            hand.keep_unseen();
            hand.reads();
        }
    };
    let sent = || hands.map(|hand| hand.machine.sent.take()).concat();
    rounds();
    sent();
    rounds();
    sent()
}

/// A computer that let a phone into its account and took it out again after it was copied, and the
/// copy. The copy follows the phone in and not out: taking a device out makes the sender's own keys
/// anew, and nobody reads those from the sender's leaf.
fn apart() -> (Hand, Hand) {
    let (chain, laptop, _desk) = talking();
    let copy = copied(&laptop);
    assert!(copy.open_chat(), "it stands where the first one does");
    approve(&chain, LAPTOP, PHONE);
    Hand::new(&chain, ADA, PHONE).open_chat();
    assert!(laptop.open_chat());
    assert_eq!(go_on([&laptop, &copy]), Vec::<String>::new());
    assert!(copy.open_chat(), "it missed nothing yet");

    remove(&chain, LAPTOP, PHONE);
    assert!(laptop.open_chat());
    assert_eq!(copy.keep_devices(false), Ended::Taken);
    (laptop, copy)
}

#[test]
fn a_computer_and_its_copy_never_start_the_accounts_group_again_by_themselves() {
    let (laptop, copy) = apart();
    assert_eq!(go_on([&laptop, &copy]), Vec::<String>::new());
    assert_eq!(laptop.generation(), 0);
    assert_eq!(laptop.keep_devices(false), Ended::Within);
    assert_eq!(copy.keep_devices(false), Ended::Taken);
}

#[test]
fn a_press_brings_one_of_the_two_in_and_the_other_waits_for_its_own() {
    let (laptop, copy) = apart();
    for (generation, pressed, other) in [(1, &copy, &laptop), (2, &laptop, &copy)] {
        assert!(pressed.press());
        assert_eq!(other.keep_devices(false), Ended::Taken);
        assert_eq!(go_on([pressed, other]), Vec::<String>::new());
        assert_eq!(pressed.generation(), generation);
        assert_eq!(pressed.keep_devices(false), Ended::Within);
        assert_eq!(other.keep_devices(false), Ended::Taken);
    }
}

#[test]
fn two_copies_that_start_the_group_at_once_know_whose_landed() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    laptop.held();
    let both = [copied(&laptop), laptop].map(|hand| hand.in_windows(1));
    let both = both.into_iter().flatten().collect::<Vec<Hand>>();
    for hand in &both {
        let (host, held) = (&hand.machine, hand.held());
        let enroll =
            async || devices_sealed::enroll::<Sealed<Rooms>>(host, &held, LAPTOP, false).await;
        let enrolled = devices_sealed::turns::<Sealed<Rooms>, _>(host, &held, enroll);
        assert_eq!(block_on(enrolled), Ok(Ended::Within));
    }

    let ended = keep_at_once(&both, false);
    for hand in &both {
        let sent = hand.machine.sent.borrow();
        let founds = sent.iter().any(|sent| sent == "FoundDeviceGroup");
        assert!(founds, "neither saw the other's: {sent:?}");
    }
    let within = ended.iter().filter(|ended| **ended == Ended::Within);
    assert_eq!(within.count(), 1, "{ended:?}");
    assert!(ended.contains(&Ended::Taken), "{ended:?}");
    assert_eq!(both[0].generation(), 0);
}

#[test]
fn a_device_that_heard_no_answer_to_its_founding_stands_in_the_group_it_started() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    laptop.machine.hears_no_founding.set(true);
    assert_eq!(laptop.keep_devices(false), Ended::Within);
    assert!(!laptop.machine.hears_no_founding.get());
    assert_eq!(laptop.generation(), 0);
    assert_eq!(laptop.keep_devices(false), Ended::Within);
}

#[test]
fn a_device_whose_founding_lands_after_it_heard_no_answer_stands_in_the_group_it_started() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    laptop.machine.founds_late.set(true);
    let held = laptop.held();
    let kept = keep_account::<Rooms>(&laptop.machine, &held, LAPTOP, false);
    assert_eq!(block_on(kept), Err(fault("no answer came")));
    let founding = laptop.machine.late_founding.take().unwrap();
    laptop.machine.send(identity::PROGRAM, &founding).unwrap();
    assert_eq!(laptop.keep_devices(false), Ended::Within);
    assert_eq!(laptop.generation(), 0);
}
