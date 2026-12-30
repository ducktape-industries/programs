//! Devices of several accounts with encryption's code on each, over the real program.
use std::collections::BTreeSet;

use encryption_contract::{
    COPY, CopyState, KeyCopy, Op, Opener, Owed, PageRequest, Public, Query, Reply, Resource,
    SCHEME, Work,
};
use encryption_role::{Ask, DAMAGED, KEY_BEHIND, NO_KEY, NOT_ALLOWED, Until};
use program::abi;
use rig::Network;
use thing_keys::ThingKey;

use crate::Usable;
use crate::testing::{Device, KEEPER, Own, a_moved_key_is_heard_of, founds, owns, says};

const LETTER: &[u8] = b"See you at 9";
const ANY: Until = Until::Next { after: None };
const NEXT: Until = Until::Next { after: Some(1) };

fn the(id: &str) -> Resource {
    Resource::new(KEEPER, "box", id)
}

fn founded() -> (Network, u64, u64) {
    let net = Network::new();
    founds::<scheduler::Scheduler, subscriptions::Subscriptions, encryption::Encryption>(&net);
    let (me, mina) = (net.me(), net.person("Mina Park"));
    owns(&net, Own::Makes(me));
    owns(&net, Own::Makes(mina));
    (net, me, mina)
}

fn makes(net: &Network, id: &str, openers: &[u64]) {
    let made = Op::Create {
        kind: "box".to_owned(),
        id: id.to_owned(),
        openers: openers.to_vec(),
    };
    says(net, &made);
}

fn changes(net: &Network, id: &str, joined: &[u64], left: &[u64]) {
    let changed = Op::Openers {
        kind: "box".to_owned(),
        id: id.to_owned(),
        joined: joined.to_vec(),
        left: left.to_vec(),
    };
    says(net, &changed);
}

fn owed_to(net: &Network, account: u64) -> Vec<Owed> {
    let asked = Query::Owed {
        page: PageRequest::first(50),
    };
    match net.query_by(account, encryption_contract::PROGRAM, &asked) {
        Ok(Reply::Owed(page)) => page.items,
        other => panic!("{other:?}"),
    }
}

fn openers(net: &Network, id: &str) -> Vec<Opener> {
    let asked = Query::Openers {
        thing: the(id),
        page: PageRequest::first(100),
    };
    match net.query(encryption_contract::PROGRAM, &asked) {
        Ok(Reply::Openers(Some(page))) => page.items,
        other => panic!("{other:?}"),
    }
}

fn code<T: std::fmt::Debug>(refused: Result<T, error::Error>) -> String {
    refused.unwrap_err().code
}

#[test]
fn what_one_encrypts_opens_for_each_who_opens_the_thing_and_for_nobody_else() {
    let (net, me, mina) = founded();
    let jun = net.person("Jun");
    makes(&net, "3", &[me, mina]);
    let mine = Device::of(&net, me);
    assert_eq!(code(mine.encrypt(&the("3"), "a letter", LETTER)), NO_KEY);
    mine.pays();

    let sealed = mine.encrypt(&the("3"), "a letter", LETTER).unwrap();
    for opens in [mine, Device::of(&net, mina)] {
        let opened = opens.decrypt(&the("3"), "a letter", &sealed);
        assert_eq!(opened, Ok(LETTER.to_vec()));
    }
    let stranger = Device::of(&net, jun);
    let refused = stranger.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(code(refused), NOT_ALLOWED);
}

#[test]
fn whoever_opens_nothing_of_a_thing_still_encrypts_for_those_who_do() {
    let (net, me, _) = founded();
    makes(&net, "3", &[me]);
    let mine = Device::of(&net, me);
    mine.pays();
    let stranger = Device::of(&net, net.person("Jun"));
    let sealed = stranger.encrypt(&the("3"), "a letter", LETTER).unwrap();
    let opened = mine.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(opened, Ok(LETTER.to_vec()));
    let read_back = stranger.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(code(read_back), NOT_ALLOWED);
}

#[test]
fn a_text_opens_in_its_own_place_alone() {
    let (net, me, _) = founded();
    makes(&net, "3", &[me]);
    makes(&net, "4", &[me]);
    let mine = Device::of(&net, me);
    mine.pays();
    let sealed = mine.encrypt(&the("3"), "a letter", LETTER).unwrap();
    for (thing, item) in [("3", "another"), ("4", "a letter")] {
        let opened = mine.decrypt(&the(thing), item, &sealed);
        assert_eq!(code(opened), DAMAGED);
    }
    let another_programs = Ask::Decrypt {
        kind: "box".to_owned(),
        id: "3".to_owned(),
        item: "a letter".to_owned(),
        sealed,
    };
    assert_eq!(code(mine.answer("a-stranger", another_programs)), NO_KEY);
}

#[test]
fn one_let_in_reads_what_was_there_and_one_let_out_nothing_that_comes() {
    let (net, me, mina) = founded();
    makes(&net, "3", &[me]);
    let (mine, minas) = (Device::of(&net, me), Device::of(&net, mina));
    mine.pays();
    let before = mine.encrypt(&the("3"), "before", LETTER).unwrap();

    changes(&net, "3", &[mina], &[]);
    let not_yet = minas.decrypt(&the("3"), "before", &before);
    assert_eq!(code(not_yet), NO_KEY);
    mine.pays();
    let opened = minas.decrypt(&the("3"), "before", &before);
    assert_eq!(opened, Ok(LETTER.to_vec()));

    changes(&net, "3", &[], &[me]);
    assert_eq!(code(mine.encrypt(&the("3"), "after", LETTER)), KEY_BEHIND);
    assert_eq!(minas.came(&the("3"), NEXT), Ok(Usable::Later));
    minas.pays();
    assert_eq!(minas.came(&the("3"), NEXT), Ok(Usable::Now(2)));
    let after = minas.encrypt(&the("3"), "after", LETTER).unwrap();
    assert_eq!(after.version, 2);
    assert_eq!(code(mine.decrypt(&the("3"), "after", &after)), NOT_ALLOWED);

    let anew = Device::of(&net, mina);
    for (item, sealed) in [("before", before), ("after", after)] {
        let opened = anew.decrypt(&the("3"), item, &sealed);
        assert_eq!(opened, Ok(LETTER.to_vec()));
    }
}

#[test]
fn a_lost_phone_has_the_next_key_made_with_nothing_pressed() {
    let (net, me, mina) = founded();
    makes(&net, "3", &[me, mina]);
    let (mine, minas) = (Device::of(&net, me), Device::of(&net, mina));
    mine.pays();
    owns(&net, Own::LosesADevice(mina));
    assert_eq!(
        code(mine.encrypt(&the("3"), "a letter", LETTER)),
        KEY_BEHIND
    );
    a_moved_key_is_heard_of(&net);
    mine.pays();
    let sealed = mine.encrypt(&the("3"), "a letter", LETTER).unwrap();
    assert_eq!(sealed.version, 2);
    assert_eq!(code(minas.decrypt(&the("3"), "a letter", &sealed)), NO_KEY);

    owns(&net, Own::Makes(mina));
    a_moved_key_is_heard_of(&net);
    mine.pays();
    let opened = minas.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(opened, Ok(LETTER.to_vec()));
}

#[test]
fn a_device_its_own_key_has_not_come_to_says_which_version_it_waits_for() {
    let (net, me, _) = founded();
    makes(&net, "3", &[me]);
    let mine = Device::of(&net, me);
    mine.pays();
    let sealed = mine.encrypt(&the("3"), "a letter", LETTER).unwrap();

    let new_phone = Device::of(&net, me);
    new_phone.has(1, false);
    let opens = |phone: &Device| phone.came(&the("3"), Until::Opens { version: 1 });
    assert_eq!(opens(&new_phone), Ok(Usable::With(BTreeSet::from([1]))));
    assert_eq!(new_phone.came(&the("3"), ANY), Ok(Usable::Now(1)));
    let not_yet = new_phone.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(code(not_yet), NO_KEY);
    new_phone.has(1, true);
    assert_eq!(opens(&new_phone), Ok(Usable::Now(1)));
    let opened = new_phone.decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(opened, Ok(LETTER.to_vec()));
}

#[test]
fn a_version_from_before_opens_once_somebody_who_opens_both_brings_it() {
    let (net, me, mina) = founded();
    let jun = net.person("Jun");
    owns(&net, Own::Makes(jun));
    makes(&net, "3", &[me, jun]);
    let (mine, minas) = (Device::of(&net, me), Device::of(&net, mina));
    mine.pays();
    let before = mine.encrypt(&the("3"), "before", LETTER).unwrap();
    changes(&net, "3", &[mina], &[]);
    changes(&net, "3", &[], &[me]);
    minas.pays();
    let after = minas.encrypt(&the("3"), "after", LETTER).unwrap();
    let opened = minas.decrypt(&the("3"), "after", &after);
    assert_eq!(opened, Ok(LETTER.to_vec()));

    let opens = Until::Opens { version: 1 };
    let not_yet = minas.decrypt(&the("3"), "before", &before);
    assert_eq!(code(not_yet), NO_KEY);
    assert_eq!(minas.came(&the("3"), ANY), Ok(Usable::Now(2)));
    assert_eq!(minas.came(&the("3"), opens), Ok(Usable::Later));
    Device::of(&net, jun).pays();
    assert_eq!(minas.came(&the("3"), opens), Ok(Usable::Now(1)));
    let opened = minas.decrypt(&the("3"), "before", &before);
    assert_eq!(opened, Ok(LETTER.to_vec()));
}

#[test]
fn whoever_is_let_out_waits_for_no_key_to_open() {
    let (net, me, mina) = founded();
    makes(&net, "3", &[me, mina]);
    Device::of(&net, me).pays();
    changes(&net, "3", &[], &[mina]);
    let opens = Until::Opens { version: 1 };
    let refused = Device::of(&net, mina).came(&the("3"), opens);
    assert_eq!(code(refused), NOT_ALLOWED);
}

#[test]
fn a_copy_that_opens_nothing_is_said_to_and_its_reader_makes_the_next_key() {
    let (net, me, mina) = founded();
    makes(&net, "3", &[me, mina]);
    let copy = |account| KeyCopy {
        account,
        under: 1,
        sealed: vec![0; COPY],
    };
    let made = Op::NewKey {
        thing: the("3"),
        over: None,
        public: Public {
            scheme: SCHEME.to_owned(),
            key: ThingKey::new([7; 32]).public(),
        },
        copies: vec![copy(me), copy(mina)],
        back: None,
    };
    net.submit(me, encryption_contract::PROGRAM, &made).unwrap();
    let minas = Device::of(&net, mina);
    minas.pays();
    let sealed = minas.encrypt(&the("3"), "a letter", LETTER).unwrap();
    assert_eq!(sealed.version, 2);
    let opened = Device::of(&net, me).decrypt(&the("3"), "a letter", &sealed);
    assert_eq!(opened, Ok(LETTER.to_vec()));
}

#[test]
fn more_people_than_an_op_seals_to_all_get_the_key() {
    let (net, me, _) = founded();
    let mut opens = vec![me];
    for number in 0..encryption_contract::COPIES_IN_AN_OP {
        let somebody = net.person(&format!("Reader {number}"));
        owns(&net, Own::Makes(somebody));
        opens.push(somebody);
    }
    makes(&net, "3", &opens);
    Device::of(&net, me).pays();
    let states: Vec<CopyState> = openers(&net, "3").iter().map(|row| row.state).collect();
    assert_eq!(states, vec![CopyState::Opens; opens.len()]);
    for account in opens {
        assert_eq!(owed_to(&net, account), []);
    }
}

#[test]
fn an_account_with_no_key_of_its_own_makes_none_and_stays_asked() {
    let net = Network::new();
    founds::<scheduler::Scheduler, subscriptions::Subscriptions, encryption::Encryption>(&net);
    let me = net.me();
    makes(&net, "3", &[me]);
    let mine = Device::of(&net, me);
    mine.pays();
    let work: Vec<Work> = (owed_to(&net, me).into_iter())
        .map(|owed| owed.work)
        .collect();
    assert_eq!(work, [Work::NewKey { takes_back: false }]);
    assert_eq!(mine.came(&the("3"), ANY), Ok(Usable::Later));
}

#[test]
fn keys_from_before_are_had_back_by_name_from_whoever_brought_one() {
    let (net, me, mina) = founded();
    makes(&net, "3", &[me, mina]);
    let (mine, minas) = (Device::of(&net, me), Device::of(&net, mina));
    mine.pays();
    let bring = |key| Ask::Bring {
        kind: "box".to_owned(),
        id: "3".to_owned(),
        name: "key/1".to_owned(),
        key,
    };
    mine.answer(KEEPER, bring([1; 32])).unwrap();
    minas.answer(KEEPER, bring([2; 32])).unwrap();
    changes(&net, "3", &[], &[me]);
    minas.pays();
    let brought = |name: &str| {
        let ask = Ask::Brought {
            kind: "box".to_owned(),
            id: "3".to_owned(),
            name: name.to_owned(),
        };
        let answered = Device::of(&net, mina).answer(KEEPER, ask).unwrap();
        let mut keys: Vec<[u8; 32]> = abi::decode(&answered).unwrap();
        keys.sort();
        keys
    };
    assert_eq!(brought("key/1"), [[1; 32], [2; 32]]);
    assert_eq!(brought("key/2"), Vec::<[u8; 32]>::new());
}
