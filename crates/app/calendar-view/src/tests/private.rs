//! Private events: what is written of one goes encrypted, and only its people read it.
use std::cell::Cell;

use calendar_contract::{Sealed, WORDS, Words};
use encryption_role::{Ask, NO_KEY, ROLE};
use view::methods::{AskDevice, StoreSet, WaitDevice, decode, encode};

use super::made::{private, shown, whole, with};
use super::*;

/// Which key of the event this device has, if any.
type Key = Rc<Cell<Option<u32>>>;

/// A text as the keeper of the keys here gives it out: turned round.
fn turned(text: &[u8]) -> Vec<u8> {
    text.iter().rev().copied().collect()
}

fn sealed(title: &str, version: u32) -> Sealed {
    let words = Words {
        title: title.into(),
        ..Words::default()
    };
    Sealed {
        version,
        bytes: turned(&encode(&words)),
    }
}

fn title_in(sealed: &Sealed) -> String {
    decode::<Words>(&turned(&sealed.bytes)).unwrap().title
}

fn on_a_device(net: Net, key: &Key, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    let host = cx.host();
    host.fills(ROLE, Some("locks"));
    let has = key.clone();
    host.handle::<AskDevice>(move |asked| {
        assert_eq!(asked.to, ROLE);
        let Some(version) = has.get() else {
            return Err(Error::new(NO_KEY, "no device made this key yet"));
        };
        match decode(&asked.body).unwrap() {
            Ask::Encrypt { item, plain, .. } if item == WORDS => Ok(encode(&Sealed {
                version,
                bytes: turned(&plain),
            })),
            Ask::Decrypt { item, sealed, .. } if item == WORDS => Ok(turned(&sealed.bytes)),
            other => panic!("the view asks the keys {other:?}"),
        }
    });
    let has = key.clone();
    host.handle_or_hold::<WaitDevice>(move |_| Some(Ok(encode(&has.get()?))));
    host.handle::<Submit<Contract>>(|op| {
        let made = matches!(op, Op::Create { .. }).then(|| encode(&9u64));
        Ok(applied(made.unwrap_or_default()))
    });
    cx.simulate_resize(1440., 900.);
    cx.open::<Calendar>();
    seat(&mut cx, route);
    cx
}

fn dentist(sealed: Option<Sealed>, people: &[u64]) -> Thing {
    let at = shown("", "2027-02-04 10:00", "2027-02-04 11:00");
    let item = private(with(at, people), sealed);
    super::made::joined(item, 9, &[])
}

fn is_kept_here(cx: &TestAppContext) -> bool {
    let kept = cx.host().requests::<StoreSet>().into_iter().rev();
    let mut drafts = kept.filter(|(key, _)| key == "private");
    let last = drafts.next().and_then(|(_, drafts)| drafts);
    last.is_some_and(|drafts| drafts != encode(&Vec::<u8>::new()))
}

#[test]
fn a_private_event_is_made_without_a_word_and_its_words_follow_encrypted() {
    let key = Key::default();
    let net = Net {
        whole: Some(whole(&dentist(None, &[MINA]), Vec::new())),
        ..Net::of(Vec::new())
    };
    let mut cx = on_a_device(net, &key, "");
    press(&mut cx, "calendar-new");
    types(&mut cx, "calendar-form-title", "Dentist");
    press(&mut cx, "calendar-form-private");
    says(&cx, "Everybody else sees who is busy");
    press(&mut cx, "calendar-form-save");
    let [
        Op::Create {
            title: None,
            people,
            private: true,
            ..
        },
    ] = &sent(&cx)[..]
    else {
        panic!("it is made without a word: {:?}", sent(&cx));
    };
    assert_eq!(people, &[MINA]);
    // its key is still to be made, and what was written stays on this device meanwhile
    says(&cx, "What you wrote is being encrypted and sent.");
    says(&cx, "Dentist");
    assert!(is_kept_here(&cx));
    key.set(Some(1));
    cx.host().answer_held::<WaitDevice>();
    cx.run_until_parked();
    let ops = sent(&cx);
    let Some(Op::Seal {
        event: 9,
        words,
        over: 0,
    }) = ops.last()
    else {
        panic!("its words follow: {ops:?}");
    };
    assert_eq!((words.version, title_in(words).as_str()), (1, "Dentist"));
    assert!(!is_kept_here(&cx));
    says(&cx, "Dentist");
}

#[test]
fn a_private_event_is_called_by_its_name_for_its_people_and_busy_for_the_rest() {
    let key = Key::new(Cell::new(Some(1)));
    let mine = Net::of(vec![dentist(Some(sealed("Dentist", 1)), &[MINA])]);
    says(&on_a_device(mine, &key, ""), "Dentist");
    let theirs = dentist(Some(sealed("Dentist", 1)), &[JUN]);
    let net = Net {
        whole: Some(whole(&theirs, Vec::new())),
        ..Net::of(vec![theirs])
    };
    let cx = on_a_device(net, &key, "9/1/1");
    says_no(&cx, "Dentist");
    says(&cx, "Jun, busy");
    assert!(cx.find("calendar-event-menu").is_none());
    assert!(cx.host().requests::<AskDevice>().is_empty());
}

#[test]
fn words_that_wait_for_their_key_are_read_once_it_is_here() {
    let key = Key::default();
    let item = dentist(Some(sealed("Dentist", 1)), &[MINA, JUN]);
    let net = Net {
        whole: Some(whole(&item, Vec::new())),
        ..Net::of(vec![item])
    };
    let mut cx = on_a_device(net, &key, "9/1/1");
    says(&cx, "This device can’t open it yet.");
    key.set(Some(1));
    cx.host().answer_held::<WaitDevice>();
    cx.run_until_parked();
    says(&cx, "Dentist");
    says_no(&cx, "This device can’t open it yet.");
}

#[test]
fn what_was_written_over_older_words_is_not_lost() {
    let key = Key::new(Cell::new(Some(1)));
    let item = dentist(Some(sealed("Dentist", 1)), &[MINA, JUN]);
    let net = Net {
        whole: Some(whole(&item, Vec::new())),
        ..Net::of(vec![item])
    };
    let mut cx = on_a_device(net, &key, "9/1/1");
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(refused("stale", "the words were written since")));
    press(&mut cx, "calendar-event-menu");
    picks(&mut cx, say!(change));
    types(&mut cx, "calendar-form-title", "Dentist, upstairs");
    press(&mut cx, "calendar-form-save");
    says(&cx, "Somebody else changed what it says meanwhile.");
    cx.host()
        .handle::<Submit<Contract>>(|_| Ok(applied(Vec::new())));
    press(&mut cx, "calendar-draft-puts");
    let ops = sent(&cx);
    let Some(Op::Seal { words, over: 1, .. }) = ops.last() else {
        panic!("it is written over what stands now: {ops:?}");
    };
    assert_eq!(title_in(words), "Dentist, upstairs");
    says(&cx, "Dentist, upstairs");
    assert!(!is_kept_here(&cx));
}
