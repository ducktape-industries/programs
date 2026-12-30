//! The page over the fake node, the real programs and a member the app holds for each device: which device
//! has the key, what one that waits is told, and that nothing goes on without the others unasked.
use mls::PROGRAM;
use rig::{KeptMember, Network};
use view::methods::KeyMls;
use view::testing::{FakeHost, TestAppContext, sweep};

use super::*;

mod answers;
mod closed;

const PRESS: &str = "key-press";
const GOES_ON: &str = "key-goes-on";
const LEAVES: &str = "key-leaves";
const FIRST: &str = "Device 1";
const SECOND: &str = "Device 2";

fn network() -> Network {
    let net = Network::new();
    net.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    net.seat::<mls::Mls>(PROGRAM);
    net.give_role(mls::ROLE, PROGRAM);
    net
}

/// Random bytes as an app gives them, other ones at each ask.
fn draws_random(host: &FakeHost) {
    let mut drawn = 0u64;
    host.handle::<HostRandom>(move |length| {
        drawn += 1;
        let bytes = drawn.to_le_bytes().into_iter().cycle();
        Ok(bytes.take(length as usize).collect())
    });
}

/// The app on one device of the account, open at the page.
struct Screen {
    net: Network,
    key: Vec<u8>,
    _member: KeptMember,
    cx: TestAppContext,
}

impl Screen {
    fn unopened(net: &Network, key: Vec<u8>) -> Screen {
        Screen::kept_by(net, key, net.a_member())
    }

    fn kept_by(net: &Network, key: Vec<u8>, member: KeptMember) -> Screen {
        net.sign_with(&key);
        let cx = TestAppContext::new();
        let host = cx.host();
        net.back(&host);
        net.signs_for(PROGRAM, &host);
        member.answers(&host);
        draws_random(&host);
        Screen {
            net: net.clone(),
            key,
            _member: member,
            cx,
        }
    }

    fn opened(net: &Network, key: Vec<u8>) -> Screen {
        let mut screen = Screen::unopened(net, key);
        screen.opens(Some(net.me()));
        screen
    }

    fn opens(&mut self, account: Option<u64>) {
        self.cx.open::<EncryptionKey>();
        self.net.sign_with(&self.key);
        self.cx.host().stream::<HostSession>().send(Session {
            account,
            chain_id: self.net.chain_id(),
            ..self.net.session()
        });
        self.runs();
    }

    fn runs(&mut self) {
        self.net.sign_with(&self.key);
        self.cx.run_until_parked();
    }

    fn presses(&mut self, on: &str) {
        self.net.sign_with(&self.key);
        self.cx.simulate_click(on);
        self.runs();
    }

    fn sees(&self, words: &str) {
        assert!(self.cx.has_text(words), "{words}: {:?}", self.cx.texts());
    }

    fn sees_nothing_of(&self, words: &str) {
        assert!(!self.cx.has_text(words), "{words}: {:?}", self.cx.texts());
    }

    fn draws(&self, key: &str) -> bool {
        self.cx.find(key).is_some()
    }

    /// The rows as they stand: whose, and what each says of the key.
    fn rows(&self) -> Vec<(String, String)> {
        let texts = self.cx.texts();
        let named = |text: &&String| text.starts_with("Device ");
        let at = |name: &String| texts.iter().position(|text| text == name).unwrap();
        let said = |name: &String| {
            let mut after = texts[at(name) + 1..].iter();
            let said = after.find(|text| *text != say!(this_device));
            said.cloned().unwrap_or_default()
        };
        let named = texts.iter().filter(named);
        named.map(|name| (name.clone(), said(name))).collect()
    }
}

fn row(name: &str, says: &str) -> (String, String) {
    (name.to_owned(), says.to_owned())
}

fn first(net: &Network) -> Screen {
    let key = net.key_of(net.me());
    Screen::opened(net, key)
}

/// An account whose first device has the key and is off, seen from a second one that never had it.
fn waiting() -> (Network, Screen, Screen) {
    let net = network();
    let laptop = first(&net);
    let phone = net.another_key(net.me());
    let phone = Screen::opened(&net, phone);
    (net, laptop, phone)
}

#[test]
fn the_first_device_of_an_account_makes_its_key_as_the_page_opens_and_has_nothing_to_press() {
    let net = network();
    let laptop = first(&net);
    laptop.sees(say!(this_device_has_your_key));
    laptop.sees(say!(this_device));
    assert_eq!(laptop.rows(), [row(FIRST, say!(has_the_key))]);
    assert!(!laptop.draws(PRESS));
}

#[test]
fn a_second_device_waits_until_the_first_is_on_and_each_page_says_who_has_the_key() {
    let net = network();
    let mut laptop = first(&net);
    let phone = net.another_key(net.me());
    laptop.runs();
    let unopened = row(SECOND, say!(gets_key_after_opening_app));
    assert_eq!(laptop.rows(), [row(FIRST, say!(has_the_key)), unopened]);
    let mut phone = Screen::opened(&net, phone);
    phone.sees(say!(this_device_waits_for_your));
    let waits = row(SECOND, say!(waits_for_a_device_that));
    assert_eq!(phone.rows(), [waits, row(FIRST, say!(has_the_key))]);
    laptop.runs();
    phone.runs();
    phone.sees(say!(this_device_has_your_key));
    let both = [
        row(SECOND, say!(has_the_key)),
        row(FIRST, say!(has_the_key)),
    ];
    assert_eq!(phone.rows(), both);
}

#[test]
fn a_device_goes_on_without_the_others_only_after_it_said_what_that_means() {
    let (net, _laptop, mut phone) = waiting();
    let height = net.height();
    phone.presses(PRESS);
    phone.sees(say!(ask_make_a_new_key));
    phone.sees(say!(what_comes_from_now_on));
    phone.presses(LEAVES);
    phone.sees_nothing_of(say!(ask_make_a_new_key));
    assert_eq!(net.height(), height, "nothing was sent for a question");
    phone.presses(PRESS);
    phone.presses(GOES_ON);
    phone.sees(say!(this_device_has_your_key));
    assert!(!phone.draws(PRESS));
    assert!(!phone.draws(GOES_ON));
    let both = [
        row(SECOND, say!(has_the_key)),
        row(FIRST, say!(has_the_key)),
    ];
    assert_eq!(
        phone.rows(),
        both,
        "the other is in the new group once it is on"
    );
}

#[test]
fn two_copies_under_one_key_say_so_and_the_one_that_is_pressed_gets_the_key() {
    let net = network();
    let key = net.key_of(net.me());
    let mut old = Screen::opened(&net, key.clone());
    let mut new = Screen::opened(&net, key);
    new.sees(say!(this_device_has_your_key));
    old.runs();
    old.sees(say!(another_copy_gets_your_key));
    assert_eq!(old.rows(), [row(FIRST, say!(another_copy_has_the_key))]);
    old.presses(PRESS);
    old.sees(say!(ask_use_this_copy));
    old.presses(GOES_ON);
    old.sees(say!(this_device_has_your_key));
    new.runs();
    new.sees(say!(another_copy_gets_your_key));
}

#[test]
fn recovery_words_are_no_device() {
    let net = network();
    let me = net.me();
    let (laptop, paper) = (net.key_of(me), net.another_key(me));
    net.sign_with(&paper);
    let publish = identity_contract::Op::PublishRecoveryKey {
        scheme: "paper".into(),
        sealing_key: vec![7; 32],
    };
    net.submit(me, identity_contract::PROGRAM, &publish)
        .unwrap();
    let laptop = Screen::opened(&net, laptop);
    assert_eq!(laptop.rows(), [row(FIRST, say!(has_the_key))]);
}

#[test]
fn an_app_that_keeps_no_member_is_told_to_update_and_offers_no_press() {
    let net = network();
    let mut screen = Screen::unopened(&net, net.key_of(net.me()));
    let host = screen.cx.host();
    host.refuse::<KeyMls>(refusal::UNKNOWN_REQUEST, "key.mls");
    screen.opens(Some(net.me()));
    screen.sees(say!(update_the_app_to_get));
    assert!(!screen.draws(PRESS));
}

#[test]
fn a_page_that_did_not_read_says_why_and_reads_on_a_press() {
    let net = network();
    let mut screen = Screen::unopened(&net, net.key_of(net.me()));
    let host = screen.cx.host();
    host.refuse::<Query<mls::Contract>>("node_failed", "the node is away");
    screen.opens(Some(net.me()));
    let said = "Your devices did not read: the node is away";
    screen.sees(said);
    let answers = net.clone();
    host.handle::<Query<mls::Contract>>(move |asked| answers.query(PROGRAM, &asked));
    screen.presses("key-retry");
    screen.sees_nothing_of(said);
    screen.sees(say!(this_device_has_your_key));
}

#[test]
fn whoever_has_no_account_is_led_to_one() {
    let net = network();
    let mut screen = Screen::unopened(&net, net.key_of(net.me()));
    screen.opens(None);
    let key = screen.cx.host().stream::<WatchKey>();
    key.send(KeyState::Open("0102".into()));
    screen.runs();
    screen.sees("No account on this network");
}

#[test]
fn it_fits_a_phone_with_its_question_open() {
    let (_net, _laptop, mut phone) = waiting();
    sweep(&mut phone.cx, |cx| {
        cx.simulate_click(PRESS);
        cx.run_until_parked();
        cx.simulate_click(LEAVES);
        cx.run_until_parked();
    });
}
