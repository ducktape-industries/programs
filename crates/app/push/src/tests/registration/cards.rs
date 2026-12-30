//! A device's cards over a MockHost: raised only of what its program says is under way, moved by the
//! subscriptions role alone, and gone with the last device that shows them.
use ::program::implements::Called;
use std::cell::RefCell;

use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSerialize};
use store::progress::{LinkProgress, Over, Progress, ProgressAsk, Progresses, Tone, answer, look};
use subscriber_trait::Announcement;
use subscriptions_trait::Op as Subscribing;

use super::*;
use crate::cards::{Card, MOVED, announced, cards, cards_at, dropped, lower, raise};
use crate::devices::retire_gone;

const TASK: &str = "task/7";
const OTHER: &str = "task/8";
const PHONE: [u8; 32] = [9; 32];
const PAD: [u8; 32] = [8; 32];
const SEAT: &str = "subscriptions";

thread_local! {
    static SAYS: RefCell<Option<Progress>> = const { RefCell::new(None) };
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Asked {
    Progress(LinkProgress),
}

#[derive(BorshSerialize, BorshDeserialize)]
enum Said {
    Progress(Progresses),
}

struct Task;

impl Program for Task {
    const NAME: &'static str = "task";
    type Op = ();
    type Query = Asked;
    type Reply = Said;

    fn query(ctx: &QueryCtx, Asked::Progress(ask): Asked) -> Result<Said, Error> {
        let says = |_: &[String]| Ok(SAYS.with_borrow(Clone::clone));
        answer(ctx, ask, says, |progress| Ok(look(progress, None))).map(Said::Progress)
    }
}

fn going() -> Progress {
    Progress {
        title: "notes".into(),
        who: None,
        line: "reading".into(),
        stages: Vec::new(),
        at: 0,
        running: None,
        over: None,
        drawn: Later(None),
    }
}

fn seated() -> Env {
    let env = env();
    let roles = MockHost::roles_and(env.roles.clone(), subscriptions_trait::NAME, SEAT);
    Env { roles, ..env }
}

fn shown() -> MockHost {
    let host = world();
    host.sibling::<Task>(Task::NAME, &MockHost::default());
    SAYS.set(Some(going()));
    host
}

fn by(host: &MockHost, key: [u8; 32]) -> ExecCtx {
    host.exec(seated().signed(key.to_vec(), Some(OWNER)))
}

fn raises(host: &MockHost, key: [u8; 32], address: &str, sealed: u8) -> Result<(), Error> {
    let asks = ProgressAsk::of(Asked::Progress, Said::Progress);
    let sealed = Sealed::new(vec![sealed]);
    raise(&by(host, key), address, asks, KEY, sealed)
}

fn sent(host: &MockHost) -> Vec<(bool, String)> {
    let mut sent = Vec::new();
    for emitted in host.take_emitted() {
        assert_eq!(emitted.message.target, SEAT);
        match Called::opened::<Subscribing, _>(&emitted.message.payload) {
            Some(Subscribing::Subscribe {
                at: subscriptions_trait::Place::Address(address),
                ..
            }) => sent.push((true, address)),
            Some(Subscribing::Unsubscribe {
                at: subscriptions_trait::Place::Address(address),
            }) => sent.push((false, address)),
            other => panic!("{other:?}"),
        }
    }
    sent
}

fn of(host: &MockHost, key: [u8; 32]) -> Vec<Card> {
    let page = PageRequest::default();
    let found = cards(&host.query(seated()), &(OWNER, key.to_vec()), &page).unwrap();
    let read = |card: Open<Card>| card.read().unwrap();
    found.items.into_iter().map(read).collect()
}

fn moved(host: &MockHost, address: &str) -> Option<u64> {
    MOVED
        .get(&host.query(seated()), &address.to_owned())
        .unwrap()
}

fn activity(address: &str) -> Announcement {
    Announcement {
        n: 1,
        addresses: vec![address.into()],
        kind: "progress".into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    }
}

#[test]
fn a_card_is_raised_only_of_what_is_under_way_for_anyone_to_read() {
    let host = shown();
    SAYS.set(None);
    assert!(raises(&host, PHONE, TASK, 1).is_err());
    let over = Over {
        word: "Done".into(),
        tone: Tone::Good,
        stays: 1,
    };
    SAYS.set(Some(Progress {
        over: Some(over),
        ..going()
    }));
    assert!(raises(&host, PHONE, TASK, 1).is_err());
    SAYS.set(Some(going()));
    assert!(raises(&host, PHONE, "no such address", 1).is_err());
    let asks = ProgressAsk::of(Asked::Progress, Said::Progress);
    let to_another = Sealed::new(vec![1]);
    assert!(raise(&by(&host, PHONE), TASK, asks, [7; 32], to_another).is_err());
    let unheard = host.exec(env().signed(PHONE.to_vec(), Some(OWNER)));
    assert!(raise(&unheard, TASK, asks, KEY, Sealed::new(vec![1])).is_err());
    assert!(of(&host, PHONE).is_empty());

    raises(&host, PHONE, TASK, 1).unwrap();
    let [card] = &of(&host, PHONE)[..] else {
        panic!("one card")
    };
    assert_eq!((card.address.as_str(), card.stands), (TASK, true));
    MEMBERSHIP.set(Some(2));
    assert!(!of(&host, PHONE)[0].stands);
}

#[test]
fn push_hears_a_thing_from_the_first_device_that_shows_it_to_the_last() {
    let host = shown();
    raises(&host, PHONE, TASK, 1).unwrap();
    assert_eq!(sent(&host), [(true, TASK.into())]);
    raises(&host, PAD, TASK, 2).unwrap();
    raises(&host, PAD, TASK, 3).unwrap();
    assert!(sent(&host).is_empty(), "heard already");
    let page = PageRequest::default();
    let all = cards_at(&host.query(seated()), TASK, &page).unwrap();
    assert_eq!(all.items.len(), 2);
    lower(&by(&host, PHONE), TASK).unwrap();
    lower(&by(&host, PHONE), TASK).unwrap();
    assert!(sent(&host).is_empty(), "the other device shows it yet");
    lower(&by(&host, PAD), TASK).unwrap();
    assert_eq!(sent(&host), [(false, TASK.into())]);
    assert_eq!(moved(&host, TASK), None);
}

#[test]
fn a_card_moves_as_the_subscriptions_role_says_its_thing_did_and_by_no_one_else() {
    let host = shown();
    raises(&host, PHONE, TASK, 1).unwrap();
    let raised = moved(&host, TASK).unwrap();
    assert!(subscriber_trait::handed(&by(&host, PHONE)).is_err());
    assert_eq!(moved(&host, TASK), Some(raised));
    let role = host.exec(seated().from_program(SEAT, None));
    subscriber_trait::handed(&role).unwrap();
    announced(&role, activity(OTHER)).unwrap();
    assert_eq!(moved(&host, OTHER), None);
    announced(&role, activity(TASK)).unwrap();
    assert!(moved(&host, TASK).unwrap() > raised);
}

#[test]
fn a_card_the_relay_calls_gone_goes_alone_unless_it_was_raised_again() {
    let host = shown();
    let phone = by(&host, PHONE);
    register(&phone, KEY, vec![1]).unwrap();
    raises(&host, PHONE, TASK, 2).unwrap();
    raises(&host, PHONE, OTHER, 3).unwrap();
    let old = Device::from(&of(&host, PHONE)[0]).retired(&phone, OWNER);
    raises(&host, PHONE, TASK, 4).unwrap();
    retire_gone(&phone, &[old], &[0]).unwrap();
    assert_eq!(of(&host, PHONE).len(), 2);
    let now = Device::from(&of(&host, PHONE)[0]).retired(&phone, OWNER);
    retire_gone(&phone, &[now], &[0]).unwrap();
    let [left] = &of(&host, PHONE)[..] else {
        panic!("one card left")
    };
    assert_eq!(left.address, OTHER);
    assert!(DEVICES.has(&phone, &(OWNER, PHONE.to_vec())));
    unregister(&phone).unwrap();
    assert!(of(&host, PHONE).is_empty());
}

#[test]
fn a_card_nothing_can_be_sent_to_goes_by_its_senders_word_alone_unless_it_was_raised_again() {
    let host = shown();
    let phone = by(&host, PHONE);
    let sender = by(&host, KEY);
    raises(&host, PHONE, TASK, 1).unwrap();
    let old = [Device::from(&of(&host, PHONE)[0]).retired(&phone, OWNER)];
    assert!(dropped(&phone, &old).is_err());
    raises(&host, PHONE, TASK, 2).unwrap();
    dropped(&sender, &old).unwrap();
    let now = Device::from(&of(&host, PHONE)[0]).retired(&phone, OWNER);
    host.take_emitted();
    dropped(&sender, &[now]).unwrap();
    assert!(of(&host, PHONE).is_empty());
    assert_eq!(sent(&host), [(false, TASK.into())]);
    assert_eq!(moved(&host, TASK), None);
}
