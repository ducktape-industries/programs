//! What mls answers another program's code on a device: what was sealed to the account, to the program in
//! the role `encryption` and to no other.
use mls::{AccountKey, Answer, Ask, OPENS_FOR, Query as OfMls, Reply};
use seal::account::{At, RANDOM, seal};
use view::methods::decode;
use view::testing::TestAnswers;

use super::closed::{Closed, signed_in, two_devices};
use super::*;
use crate::answers::OpensWhatIsSealed;

const ENCRYPTION: &str = "ducktape-industries/encryption";
const LETTER: &[u8] = b"See you at 9";

/// The part of mls's code that answers on the device `on` is.
fn answers(on: &Closed) -> TestAnswers<OpensWhatIsSealed> {
    let mut answers = TestAnswers::new();
    let host = answers.host();
    on.net.sign_with(&on.key);
    on.net.back(&host);
    on.member.answers(&host);
    host.share_store(&on.notifier.host());
    host.fills(OPENS_FOR, Some(ENCRYPTION));
    answers.start();
    answers
}

/// An ask that reached the code, and that it knows whose device it is on.
fn hears(
    answers: &mut TestAnswers<OpensWhatIsSealed>,
    net: &Network,
    from: &str,
    asked: &Ask,
) -> u64 {
    let ask = answers.ask(from, asked);
    let sessions = answers.host().stream::<HostSession>();
    sessions.send(Session {
        account: None,
        ..signed_in(net)
    });
    sessions.send(signed_in(net));
    answers.run_until_parked();
    ask
}

fn said(answers: &TestAnswers<OpensWhatIsSealed>, ask: u64) -> Option<Result<Answer, Error>> {
    let answered = answers.answer(ask)?;
    Some(answered.map(|answered| decode(&answered).unwrap()))
}

fn asks(
    answers: &mut TestAnswers<OpensWhatIsSealed>,
    net: &Network,
    from: &str,
    asked: &Ask,
) -> Result<Answer, Error> {
    let ask = hears(answers, net, from, asked);
    said(answers, ask).expect("an ask is answered")
}

fn newest(net: &Network) -> AccountKey {
    let accounts = vec![net.me()];
    match net.query(PROGRAM, &OfMls::Keys { accounts }).unwrap() {
        Reply::Keys(mut keys) => keys.remove(0).unwrap(),
        other => panic!("{other:?}"),
    }
}

fn a_letter(net: &Network) -> Ask {
    let AccountKey {
        version, public, ..
    } = newest(net);
    let network = mls_keys::network(&net.chain_id());
    let at = At {
        network: network.as_bytes(),
        account: net.me(),
        version,
        label: b"letter",
    };
    Ask::Open {
        version,
        label: b"letter".to_vec(),
        sealed: seal(&public, &at, LETTER, [3; RANDOM]).unwrap(),
    }
}

#[test]
fn a_letter_opens_on_each_device_for_the_program_that_encrypts() {
    let net = network();
    let (laptop, phone) = two_devices(&net);
    let letter = a_letter(&net);
    for device in [laptop, phone] {
        let opened = asks(&mut answers(&device), &net, ENCRYPTION, &letter);
        assert_eq!(opened, Ok(Answer::Plain(LETTER.to_vec())));
    }
}

#[test]
fn no_other_program_has_anything_opened() {
    let net = network();
    let laptop = Closed::started(&net, net.key_of(net.me()));
    for asked in [a_letter(&net), Ask::Wait { version: 1 }] {
        for from in ["ducktape-industries/chat", PROGRAM] {
            let refused = asks(&mut answers(&laptop), &net, from, &asked).unwrap_err();
            assert_eq!(refused.code, "unauthorized");
            assert!(refused.message.contains(from), "{refused}");
        }
    }
}

#[test]
fn a_device_that_has_not_got_the_key_says_that_another_has_to_be_on() {
    let net = network();
    let _laptop = Closed::started(&net, net.key_of(net.me()));
    let phone = Closed::started(&net, net.another_key(net.me()));
    let opened = asks(&mut answers(&phone), &net, ENCRYPTION, &a_letter(&net));
    assert_eq!(opened, Ok(Answer::Waiting));
}

#[test]
fn a_wait_ends_as_this_devices_notifier_keeps_the_key_another_brought() {
    let net = network();
    let mut laptop = Closed::started(&net, net.key_of(net.me()));
    let mut phone = Closed::started(&net, net.another_key(net.me()));
    let mut answers = answers(&phone);
    let waits = Ask::Wait { version: 1 };
    let ask = hears(&mut answers, &net, ENCRYPTION, &waits);
    laptop.runs();
    let kept = answers.host().stream::<StoreChanges>();
    kept.send("another value".to_owned());
    answers.run_until_parked();
    assert_eq!(said(&answers, ask), None);

    phone.runs();
    kept.send("this account's secrets".to_owned());
    answers.run_until_parked();
    assert_eq!(said(&answers, ask), Some(Ok(Answer::Ready)));
    let at_once = asks(&mut answers, &net, ENCRYPTION, &waits);
    assert_eq!(at_once, Ok(Answer::Ready));
}
