//! What the code of encryption answers other programs' code on a device of the sitting account.
use std::collections::BTreeSet;

use encryption_client::Usable;
use encryption_client::testing::{Device, KEEPER, Own, a_moved_key_is_heard_of, owns};
use encryption_role::{Ask, NO_KEY, NOT_ALLOWED, Sealed, Until};
use program::abi;
use view::methods::{HostRandom, WaitDevice};
use view::testing::TestAnswers;

use super::notifier::{changes, founds, makes, network, the};
use super::*;
use crate::answers::OpensThings;

const LETTER: &[u8] = b"See you at 9";

struct Answers {
    net: Network,
    device: Device,
    part: TestAnswers<OpensThings>,
}

fn encrypts(id: &str) -> Ask {
    Ask::Encrypt {
        kind: "box".to_owned(),
        id: id.to_owned(),
        item: "a letter".to_owned(),
        plain: LETTER.to_vec(),
    }
}

fn decrypts(id: &str, sealed: &Sealed) -> Ask {
    Ask::Decrypt {
        kind: "box".to_owned(),
        id: id.to_owned(),
        item: "a letter".to_owned(),
        sealed: sealed.clone(),
    }
}

fn waits(until: Until) -> Ask {
    Ask::Wait {
        kind: "box".to_owned(),
        id: "3".to_owned(),
        until,
    }
}

fn version(answered: Option<Result<Vec<u8>, Error>>) -> u32 {
    let answered = answered.expect("the wait is over");
    abi::decode(&answered.expect("and answered")).expect("with a version")
}

impl Answers {
    fn started(net: &Network) -> Answers {
        let device = Device::of(net, net.me());
        let mut part = TestAnswers::new();
        let host = part.host();
        net.back(&host);
        device.opens(&host);
        host.handle::<HostRandom>(|length| Ok(vec![9; length as usize]));
        part.start();
        Answers {
            net: net.clone(),
            device,
            part,
        }
    }

    fn is_of(&mut self, account: Option<u64>) {
        self.part.host().stream::<HostSession>().hold(Session {
            account,
            chain_id: self.net.chain_id(),
            ..self.net.session()
        });
        self.part.run_until_parked();
    }

    fn asks(&mut self, from: &str, ask: &Ask) -> Result<Vec<u8>, Error> {
        let asked = self.part.ask(from, ask);
        self.is_of(Some(self.net.me()));
        self.part.answer(asked).expect("an ask is answered")
    }
}

#[test]
fn a_program_has_its_own_texts_encrypted_and_decrypted_and_no_other_programs() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    let mut answers = Answers::started(&net);
    answers.device.pays();
    let sealed = answers.asks(KEEPER, &encrypts("3")).unwrap();
    let sealed: Sealed = abi::decode(&sealed).unwrap();
    let opened = answers.asks(KEEPER, &decrypts("3", &sealed));
    assert_eq!(opened, Ok(LETTER.to_vec()));
    let refused = answers.asks("a-stranger", &decrypts("3", &sealed));
    assert_eq!(refused.unwrap_err().code, NO_KEY);
}

#[test]
fn what_is_asked_before_the_app_says_whose_device_it_is_waits_unless_anybody_may() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    let mut answers = Answers::started(&net);
    answers.device.pays();
    let sealed = answers.device.encrypt(&the("3"), "a letter", LETTER);
    let decrypts = answers.part.ask(KEEPER, &decrypts("3", &sealed.unwrap()));
    let encrypts = answers.part.ask(KEEPER, &encrypts("3"));
    answers.is_of(None);
    assert_eq!(answers.part.answer(decrypts), None);
    assert!(answers.part.answer(encrypts).unwrap().is_ok());
    answers.is_of(Some(net.me()));
    assert_eq!(answers.part.answer(decrypts), Some(Ok(LETTER.to_vec())));
}

#[test]
fn a_wait_to_encrypt_ends_as_a_device_makes_the_key_opened_here_or_not() {
    let net = Network::new();
    founds(&net);
    makes(&net, "3", &[net.me()]);
    let mut answers = Answers::started(&net);
    answers.device.has(1, false);
    let next = waits(Until::Next { after: None });
    let waits = answers.part.ask(KEEPER, &next);
    answers.is_of(None);
    owns(&net, Own::Makes(net.me()));
    answers.part.run_until_parked();
    assert_eq!(answers.part.answer(waits), None);
    Device::of(&net, net.me()).pays();
    answers.part.run_until_parked();
    assert_eq!(version(answers.part.answer(waits)), 1);
}

#[test]
fn a_wait_to_decrypt_on_a_new_phone_ends_as_its_accounts_own_key_comes_to_it() {
    let net = network();
    makes(&net, "3", &[net.me()]);
    Device::of(&net, net.me()).pays();
    let mut answers = Answers::started(&net);
    answers.device.has(1, false);
    let opens = waits(Until::Opens { version: 1 });
    let waits = answers.part.ask(KEEPER, &opens);
    answers.is_of(Some(net.me()));
    assert_eq!(answers.part.answer(waits), None);
    answers.device.has(1, true);
    answers.part.host().answer_held::<WaitDevice>();
    answers.part.run_until_parked();
    assert_eq!(version(answers.part.answer(waits)), 1);
}

#[test]
fn a_wait_for_a_version_from_before_ends_as_another_reader_brings_it() {
    let net = network();
    let (me, mina, jun) = (net.me(), net.person("Mina Park"), net.person("Jun"));
    owns(&net, Own::Makes(mina));
    owns(&net, Own::Makes(jun));
    makes(&net, "3", &[mina, jun]);
    Device::of(&net, mina).pays();
    changes(&net, "3", &[me], &[]);
    changes(&net, "3", &[], &[mina]);
    let mut answers = Answers::started(&net);
    answers.device.pays();
    let opens = |version| waits(Until::Opens { version });
    let newest = answers.part.ask(KEEPER, &opens(2));
    let before = answers.part.ask(KEEPER, &opens(1));
    answers.is_of(Some(me));
    assert_eq!(version(answers.part.answer(newest)), 2);
    assert_eq!(answers.part.answer(before), None);
    Device::of(&net, jun).pays();
    answers.part.run_until_parked();
    assert_eq!(version(answers.part.answer(before)), 1);
}

fn comes(version: u32) -> Ask {
    Ask::Comes {
        kind: "box".to_owned(),
        id: "3".to_owned(),
        version,
    }
}

fn is_coming(answered: Option<Result<Vec<u8>, Error>>) -> bool {
    let answered = answered.expect("it is settled");
    abi::decode(&answered.expect("and answered")).expect("with a yes or a no")
}

#[test]
fn whether_an_earlier_key_comes_is_settled_as_it_does_or_as_the_account_goes_on_without_it() {
    for goes_on_without in [false, true] {
        let net = network();
        makes(&net, "3", &[net.me()]);
        Device::of(&net, net.me()).pays();
        let mut answers = Answers::started(&net);
        answers.device.has(1, false);
        let asked = answers.part.ask(KEEPER, &comes(1));
        answers.is_of(Some(net.me()));
        assert_eq!(answers.part.answer(asked), None);
        match goes_on_without {
            true => answers.device.goes_on_without(1),
            false => answers.device.has(1, true),
        }
        answers.part.host().answer_held::<WaitDevice>();
        answers.part.run_until_parked();
        assert_eq!(is_coming(answers.part.answer(asked)), !goes_on_without);
    }
}

#[test]
fn a_text_under_several_keys_of_the_account_is_gone_only_once_none_of_them_comes() {
    let net = network();
    let (me, mina) = (net.me(), net.person("Mina Park"));
    owns(&net, Own::Makes(mina));
    makes(&net, "3", &[me, mina]);
    let laptop = Device::of(&net, me);
    laptop.pays();
    owns(&net, Own::Makes(me));
    a_moved_key_is_heard_of(&net);
    changes(&net, "3", &[], &[mina]);
    laptop.pays();
    let mut answers = Answers::started(&net);
    answers.device.has(1, false);
    answers.device.has(2, false);
    let opens = Until::Opens { version: 1 };
    let either = Usable::With(BTreeSet::from([1, 2]));
    assert_eq!(answers.device.came(&the("3"), opens), Ok(either));
    let asked = answers.part.ask(KEEPER, &comes(1));
    answers.is_of(Some(me));
    answers.device.goes_on_without(1);
    answers.part.host().answer_held::<WaitDevice>();
    answers.part.run_until_parked();
    assert_eq!(answers.part.answer(asked), None);
    answers.device.has(2, true);
    answers.part.host().answer_held::<WaitDevice>();
    answers.part.run_until_parked();
    assert!(is_coming(answers.part.answer(asked)));
}

#[test]
fn whoever_opens_nothing_of_a_thing_is_told_so() {
    let net = network();
    let mina = net.person("Mina Park");
    owns(&net, Own::Makes(mina));
    makes(&net, "3", &[mina]);
    let minas = Device::of(&net, mina);
    minas.pays();
    let sealed = minas.encrypt(&the("3"), "a letter", LETTER).unwrap();
    let mut answers = Answers::started(&net);
    let refused = answers.asks(KEEPER, &decrypts("3", &sealed));
    assert_eq!(refused.unwrap_err().code, NOT_ALLOWED);
}
