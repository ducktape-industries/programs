//! Secrets over the fake node, the real programs and a member the app holds for each device: a value
//! put in opens on this device and lies nowhere readable, and what is typed, read or being sent for
//! one secret or one account never reaches another.
use std::cell::OnceCell;

use keyscheme::KeyScheme;
use rig::{KeptMember, Network};
use secrets::{Access, Op, PROGRAM, Query, Reply, SecretKind};
use view::methods::{
    ClipboardWrite, HostNavigate, HostRandom, HostReturn, HostRoute, KeepDevice, KeyMls,
    Method as _, Navigation, OpBulk, Session, Submitted, decode, refusal,
};
use view::prelude::{Query as Asked, Submit};
use view::testing::{TestAppContext, TestNotifier};

use super::*;
use crate::notifier::SecretsDevices;

mod sharing;

const TOKEN: &str = "ghp_token";

fn network() -> Network {
    let net = Network::new();
    net.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    net.seat::<ownership::Ownership>(ownership::PROGRAM);
    net.seat::<halo::Halo>(halo::PROGRAM);
    let program = net.seat::<secrets::Secrets>(PROGRAM);
    program.borrow_mut().verifier = Some(Box::new(|scheme, key, namespace, said, proof| {
        let scheme = KeyScheme::from_scheme(scheme);
        scheme.is_some_and(|scheme| scheme.verify(key, namespace, said, proof))
    }));
    net.init(PROGRAM, &()).unwrap();
    net
}

fn keeps(op: &[u8]) -> identity::Op {
    decode(op).expect("an op of identity's")
}

fn makes(net: &Network, owner: u64, name: &str) {
    let op = Op::Create {
        name: name.into(),
        kind: SecretKind::Value,
        label: format!("The {name} token"),
        access: Access::default(),
    };
    net.submit(owner, PROGRAM, &op).unwrap();
}

/// A network on which its first person has made two secrets, with nothing in them.
fn with_secrets() -> Network {
    let net = network();
    for name in ["aws", "github"] {
        makes(&net, net.me(), name);
    }
    net
}

/// The app of one person on one device, open at Secrets.
struct Screen {
    net: Network,
    who: u64,
    key: Vec<u8>,
    member: KeptMember,
    cx: TestAppContext,
}

impl Screen {
    fn open(net: &Network, who: u64, route: &str) -> Self {
        let mut screen = Self::unopened(net, who);
        screen.opens(route);
        screen
    }

    fn unopened(net: &Network, who: u64) -> Self {
        net.sits(who);
        Self::on(net, who, net.a_member())
    }

    /// The app of a copy of this computer, made now, with Secrets not opened in it.
    fn copied(&self) -> Self {
        self.sits();
        Self::on(&self.net, self.who, self.member.copied())
    }

    fn on(net: &Network, who: u64, member: KeptMember) -> Self {
        let cx = TestAppContext::new();
        let host = cx.host();
        net.back(&host);
        member.answers(&host);
        let mut drawn = 0u64;
        host.handle::<HostRandom>(move |length| {
            drawn += 1;
            let bytes = drawn.to_le_bytes().into_iter().cycle();
            Ok(bytes.take(length as usize).collect())
        });
        Self {
            net: net.clone(),
            who,
            key: net.key_of(who),
            member,
            cx,
        }
    }

    /// The first person's own, at one of their secrets.
    fn at(name: &str) -> Self {
        let net = with_secrets();
        let route = format!("secret/{}/{name}", net.me());
        Self::open(&net, net.me(), &route)
    }

    fn at_the_list() -> Self {
        let net = with_secrets();
        Self::open(&net, net.me(), "")
    }

    /// Opened from nothing, on what this device and the network keep.
    fn opens(&mut self, route: &str) {
        self.cx.open::<Secrets>();
        self.told(Some(self.who));
        self.goes(route);
    }

    fn sits(&self) {
        self.net.sits(self.who);
        self.net.sign_with(&self.key);
    }

    fn runs(&mut self) {
        self.sits();
        self.cx.run_until_parked();
    }

    fn told(&mut self, account: Option<u64>) {
        self.sits();
        self.cx.host().stream::<HostSession>().send(Session {
            account,
            chain_id: self.net.chain_id(),
            ..self.net.session()
        });
        self.runs();
    }

    /// Somebody else signs in at this device.
    fn becomes(&mut self, who: u64) {
        self.who = who;
        self.key = self.net.key_of(who);
        self.sits();
        self.member = self.net.a_member();
        self.member.answers(&self.cx.host());
        self.told(Some(who));
    }

    fn goes(&mut self, route: &str) {
        self.cx.host().stream::<HostRoute>().send(route.to_owned());
        self.runs();
    }

    fn presses(&mut self, on: &str) {
        self.sits();
        self.cx.simulate_click(on);
        self.runs();
    }

    fn by_key(&mut self, on: &str) {
        self.sits();
        self.cx.simulate_focus(on);
        self.cx.simulate_enter(on);
        self.runs();
    }

    fn puts(&mut self, value: &str) {
        self.presses("secret-put-new");
        self.cx.simulate_input("secret-value", value);
        self.presses("secret-put");
    }

    fn types_a_new(&mut self, name: &str, value: &str) {
        self.cx.simulate_input("secret-new-name", name);
        self.cx.simulate_input("secret-new-value", value);
        self.runs();
    }

    fn may_press(&self, on: &str) -> bool {
        self.cx.interactivity(on).on_click.is_some()
    }

    /// What the program answers, as `change` makes it, or as it is again.
    fn hears(&mut self, change: impl Fn(Query, &Network) -> Result<Reply, Error> + 'static) {
        let net = self.net.clone();
        let answers = move |query| change(query, &net);
        self.cx.host().handle::<Asked<secrets::Secrets>>(answers);
        self.cx.host().stand::<secrets::Secrets>().moved();
        self.runs();
    }

    /// The program takes ops again, and those it was slow to answer.
    fn sends_again(&mut self) {
        let net = self.net.clone();
        self.cx
            .host()
            .handle::<Submit<secrets::Secrets>>(move |op| {
                let output = net.submit(net.me(), PROGRAM, &op)?;
                Ok(view::testing::applied(output))
            });
        self.sits();
        self.cx.host().answer_held::<Submit<secrets::Secrets>>();
        self.runs();
    }

    /// The network takes the ops of one press together again, and those it was slow to answer.
    fn bulks_again(&mut self) {
        let (host, net) = (self.cx.host(), self.net.clone());
        host.answer_with(OpBulk::KIND, None, move |payload| {
            net.answer(OpBulk::KIND, None, payload)
        });
        self.sits();
        host.answer_held::<OpBulk>();
        self.runs();
    }

    /// Whether the network takes the op by which this device lets the account's others in.
    fn reaches_the_others(&self, reaches: bool) {
        let net = self.net.clone();
        let submits = move |op: Vec<u8>| match keeps(&op) {
            identity::Op::CommitDeviceGroup { .. } if !reaches => {
                Err(Error::new("unavailable", "no answer"))
            }
            op => {
                let output = net.submit(net.me(), identity::PROGRAM, &op)?;
                Ok(view::testing::applied(output))
            }
        };
        let host = self.cx.host();
        host.handle::<KeepDevice>(submits);
    }

    /// This device's ops on its account's group stay on their way, those `waits` names.
    fn sends_slowly(&self, waits: impl Fn(&identity::Op) -> bool + 'static) {
        let net = self.net.clone();
        let submits = move |op: Vec<u8>| {
            let op = keeps(&op);
            let submitted = || net.submit(net.me(), identity::PROGRAM, &op);
            (!waits(&op)).then(|| submitted().map(view::testing::applied))
        };
        let host = self.cx.host();
        host.handle_or_hold::<KeepDevice>(submits);
    }

    /// Those ops land, before anything on this device hears that they did.
    fn lands(&self) {
        self.sends_slowly(|_| false);
        self.sits();
        let host = self.cx.host();
        host.answer_held::<KeepDevice>();
    }

    /// How often the group of the account's devices was started anew.
    fn starts(&self) -> u64 {
        self.devices_in().0
    }

    /// How often the group of the account's devices was started anew, and how many stand in it.
    fn devices_in(&self) -> (u64, usize) {
        let asked = identity::Query::DeviceGroup {
            program: PROGRAM.into(),
            account: self.who,
        };
        match self.net.query(identity::PROGRAM, &asked).unwrap() {
            identity::Reply::DeviceGroup(Some(group)) => {
                (group.generation, group.leaves.iter().flatten().count())
            }
            other => panic!("{other:?}"),
        }
    }

    fn refuses(&mut self, message: &str) {
        let host = self.cx.host();
        host.refuse::<Submit<secrets::Secrets>>("invalid_input", message);
    }

    fn sees(&self, texts: &[&str]) {
        for text in texts {
            assert!(self.cx.has_text(text), "{text}: {:?}", self.cx.texts());
        }
    }

    /// A refusal said where the person pressed, with room of its own.
    fn says_here(&self, said: &str) {
        self.sees(&[said]);
        assert!(!self.cx.lies_over_content("secrets-refused"), "{said}");
    }

    fn sees_none_of(&self, texts: &[&str]) {
        for text in texts {
            assert!(!self.cx.has_text(text), "{text}: {:?}", self.cx.texts());
        }
    }

    fn draws(&self, key: &str) -> bool {
        self.cx.find(key).is_some()
    }

    /// The value as it is read out, or that it is not shown.
    fn value(&self) -> String {
        let label = &self.cx.interactivity("here-value").aria.label;
        label.as_deref().unwrap_or_default().to_owned()
    }

    fn focused(&self) -> &str {
        let node = self.cx.focused().and_then(view::wire::Node::key);
        node.unwrap_or_default()
    }

    fn heard(&self, place: &str) -> Option<(Role, String)> {
        let told = self.cx.node(place).children().first()?.interactivity()?;
        let words = told.aria.label.as_deref().unwrap_or_default().to_owned();
        Some((told.role.expect("a told thing has a role"), words))
    }

    fn last_visit(&self) -> Option<Navigation> {
        self.cx.host().requests::<HostNavigate>().pop()
    }

    fn has_a_value(&self, name: &str) -> bool {
        let asked = Query::Standing {
            owner: self.who,
            name: name.into(),
            page: secrets::PageRequest::first(1),
        };
        match self.net.query(PROGRAM, &asked).unwrap() {
            Reply::Standing(Some(standing)) => standing.value.is_some(),
            other => panic!("{other:?}"),
        }
    }
}

fn answered(query: Query, net: &Network) -> Result<Reply, Error> {
    net.query(PROGRAM, &query)
}

#[test]
fn a_link_that_names_no_secret_says_so_until_one_is_opened() {
    for touch in [false, true] {
        let mut screen = Screen::at_the_list();
        screen.cx.simulate_touch(touch);
        screen.cx.simulate_link_to_nothing("ask/7");
        screen.presses("secret-github");
        assert!(!screen.draws(design::OPENS_NOTHING), "touch {touch}");
    }
}

#[test]
fn a_link_opens_its_secret_and_what_an_earlier_version_linked_opens_nothing() {
    assert_eq!(route_of(""), Some(Route::List));
    assert_eq!(route_of("ask/7"), None);
    assert_eq!(route_of("secret/x/github"), None);
    let slashed = Route::Secret {
        owner: 15,
        name: "ci/deploy key".into(),
    };
    assert_eq!(route_of(&slashed.path()), Some(slashed));
}

#[test]
fn a_value_put_in_is_hidden_until_shown_and_lies_nowhere_readable() {
    let mut screen = Screen::at("github");
    screen.sees(&[say!(no_value_yet), say!(add_value), say!(only_you)]);
    screen.puts(TOKEN);
    screen.sees_none_of(&[say!(no_value_yet), TOKEN]);
    screen.sees(&[words::PUT_NEW.said()]);
    assert_eq!(screen.value(), say!(value_hidden));

    let host = screen.net.host(PROGRAM);
    let copies: Vec<Vec<u8>> = (host.borrow().blobs.values())
        .map(|blob| blob.body.clone())
        .collect();
    assert_eq!(copies.len(), 1);
    let readable = |copy: &Vec<u8>| copy.windows(9).any(|at| at == TOKEN.as_bytes());
    assert!(!copies.iter().any(readable));

    screen.cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    screen.by_key("here-copy");
    let copied = screen.cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, [TOKEN]);
    assert_eq!(screen.cx.answers(), [(1, say!(copied))]);
    assert_eq!(screen.focused(), "here-copy");
    screen.by_key("here-show");
    let told = (Role::Status, say!(value_shown).to_owned());
    assert_eq!(screen.heard("secret-did-told-github"), Some(told));
    assert_eq!(screen.value(), TOKEN);
    screen.by_key("here-show");
    assert_eq!(screen.value(), say!(value_hidden));
}

#[test]
fn a_value_shown_is_gone_once_another_is_put() {
    let mut screen = Screen::at("github");
    screen.puts(TOKEN);
    screen.presses("here-show");
    assert_eq!(screen.value(), TOKEN);
    screen.puts("ghp_new");
    assert_eq!(screen.value(), say!(value_hidden));
    screen.presses("here-show");
    assert_eq!(screen.value(), "ghp_new");
}

#[test]
fn a_new_device_opens_an_older_value_once_a_device_from_before_comes_by() {
    let mut laptop = Screen::at("github");
    laptop.puts(TOKEN);
    let net = laptop.net.clone();
    let key = net.another_key(net.me());
    net.sign_with(&key);
    let route = format!("secret/{}/github", net.me());
    let mut phone = Screen::open(&net, net.me(), &route);
    phone.presses("here-show");
    phone.sees(&[
        say!(this_device_cant_open_it),
        say!(open_secrets_on_another),
        say!(no_other_device_save_it),
    ]);
    phone.sees_none_of(&[TOKEN]);

    laptop.runs();
    phone.runs();
    phone.presses("here-show");
    assert_eq!(phone.value(), TOKEN);
    assert!(!phone.draws("secret-to-rotate"));
}

#[test]
fn a_new_device_opens_an_older_value_with_secrets_closed_on_the_device_from_before() {
    let mut laptop = Screen::at("github");
    laptop.puts(TOKEN);
    let Screen {
        net, key, member, ..
    } = laptop;
    let new = net.another_key(net.me());
    net.sign_with(&new);
    let route = format!("secret/{}/github", net.me());
    let mut phone = Screen::open(&net, net.me(), &route);

    net.sign_with(&key);
    let mut closed = TestNotifier::<SecretsDevices>::new();
    net.back(&closed.host());
    member.answers(&closed.host());
    closed.start();
    closed.host().stream::<HostSession>().send(Session {
        chain_id: net.chain_id(),
        ..net.session()
    });
    closed.run_until_parked();
    phone.runs();
    phone.presses("here-show");
    assert_eq!(phone.value(), TOKEN);
}

#[test]
fn a_device_another_one_put_out_waits_for_it_and_never_puts_that_one_out() {
    let mut laptop = Screen::at("github");
    laptop.puts(TOKEN);
    let net = laptop.net.clone();
    let key = net.another_key(net.me());
    net.sign_with(&key);
    let mut phone = Screen::unopened(&net, net.me());
    phone.reaches_the_others(false);
    phone.opens("");
    assert_eq!(laptop.starts(), 1, "the phone's press");

    laptop.runs();
    assert_eq!(laptop.starts(), 1);
    laptop.sees(&[say!(this_device_cant_open_it)]);
    phone.reaches_the_others(true);
    phone.opens(&format!("secret/{}/github", net.me()));
    laptop.runs();
    phone.runs();
    assert_eq!(laptop.starts(), 1);
    for mut device in [laptop, phone] {
        device.presses("here-show");
        assert_eq!(device.value(), TOKEN);
    }
}

/// Two apps go on in turn, each as often as it may have something to do, with nobody looking.
fn both_go_on(one: &mut Screen, other: &mut Screen) {
    for _ in 0..5 {
        one.runs();
        other.runs();
    }
}

#[test]
fn a_computer_and_its_copy_put_each_other_out_at_a_press_alone() {
    let net = with_secrets();
    let route = format!("secret/{}/github", net.me());
    let mut first = Screen::unopened(&net, net.me());
    let mut copy = first.copied();
    first.opens(&route);
    first.puts(TOKEN);
    let taken = say!(another_device_has_the_same_key);
    copy.opens(&route);
    assert_eq!(first.starts(), 1, "opening Secrets is a press");

    both_go_on(&mut first, &mut copy);
    first.sees(&[say!(this_device_cant_open_it), taken]);
    copy.sees_none_of(&[taken]);
    let height = net.height();
    both_go_on(&mut first, &mut copy);
    assert_eq!((first.starts(), net.height()), (1, height));

    first.sends_slowly(|op| matches!(op, identity::Op::FoundDeviceGroup { .. }));
    first.presses("here-open");
    let pressed = first.cx.interactivity("here-open");
    assert!(pressed.aria.busy, "the press is seen until it is through");
    first.lands();
    both_go_on(&mut first, &mut copy);
    assert_eq!(first.starts(), 2);
    copy.sees(&[say!(this_device_cant_open_it), taken]);
    first.presses("here-show");
    assert_eq!(first.value(), TOKEN);
}

#[test]
fn a_device_that_starts_the_group_anew_as_the_other_lets_it_in_leaves_both_their_values() {
    let mut laptop = Screen::at("github");
    laptop.puts(TOKEN);
    let net = laptop.net.clone();
    let key = net.another_key(net.me());
    net.sign_with(&key);
    let mut phone = Screen::unopened(&net, net.me());
    phone.sends_slowly(|op| matches!(op, identity::Op::FoundDeviceGroup { .. }));
    phone.opens("");
    laptop.sends_slowly(|op| matches!(op, identity::Op::CommitDeviceGroup { .. }));
    laptop.runs();
    assert_eq!(laptop.devices_in(), (0, 1), "both ops are on their way");
    laptop.lands();
    assert_eq!(laptop.devices_in(), (0, 2), "the laptop let the phone in");
    phone.lands();
    assert_eq!(laptop.devices_in(), (1, 1), "the phone started anew");

    laptop.runs();
    phone.goes(&format!("secret/{}/github", net.me()));
    laptop.runs();
    phone.runs();
    assert_eq!(laptop.devices_in(), (1, 2));
    for mut device in [laptop, phone] {
        device.presses("here-show");
        assert_eq!(device.value(), TOKEN);
    }
}

#[test]
fn a_value_is_worth_rotating_once_a_device_that_could_open_it_left_the_account() {
    let mut laptop = Screen::at("github");
    let net = laptop.net.clone();
    let key = net.another_key(net.me());
    net.sign_with(&key);
    let phone = Screen::open(&net, net.me(), "");
    laptop.runs();
    laptop.puts(TOKEN);
    assert!(!laptop.draws("secret-to-rotate"));
    let remove = identity::Op::RemoveKey {
        account: laptop.who,
        key: phone.key,
    };
    laptop.sits();
    net.submit(laptop.who, identity::PROGRAM, &remove).unwrap();
    laptop.cx.host().stand::<secrets::Secrets>().moved();
    laptop.runs();
    laptop.sees(&[
        "Consider rotating this key. A device or recovery words that could open it were removed.",
    ]);
    laptop.puts("ghp_new");
    assert!(!laptop.draws("secret-to-rotate"));
}

#[test]
fn a_value_an_earlier_version_kept_is_moved_and_then_worth_rotating_until_it_is() {
    let mut screen = Screen::at("github");
    screen.hears(|query, net| {
        let mut reply = answered(query, net)?;
        if let Reply::Standing(Some(standing)) = &mut reply {
            standing.plain_on = Some(vec![1; 32]);
        }
        Ok(reply)
    });
    screen.sees(&[say!(moving_to_your_devices)]);
    screen.sees_none_of(&[say!(no_value_yet)]);
    screen.puts(TOKEN);
    let kept = OnceCell::new();
    screen.hears(move |query, net| {
        let mut reply = answered(query, net)?;
        if let Reply::Standing(Some(standing)) = &mut reply {
            let value = standing.value.as_mut().unwrap();
            value.was_in_vault = value.number == *kept.get_or_init(|| value.number);
        }
        Ok(reply)
    });
    screen.sees(&["Consider rotating this key. It was once stored unencrypted."]);
    screen.presses("secret-put-new");
    assert!(
        screen.draws("secret-to-rotate"),
        "until the new one is saved"
    );
    screen.presses("secret-put-cancel");
    screen.puts("ghp_new");
    assert!(!screen.draws("secret-to-rotate"));
}

#[test]
fn a_device_that_is_not_let_into_its_account_says_why_where_the_value_would_stand() {
    let mut screen = Screen::at("github");
    screen.puts(TOKEN);
    let route = format!("secret/{}/github", screen.who);
    let host = screen.cx.host();
    host.refuse::<KeyMls>("unavailable", "the key store is locked");
    screen.opens(&route);
    screen.sees(&["The github token"]);
    let texts = screen.cx.texts();
    let why = |text: &String| text.contains("key store is locked");
    assert!(texts.iter().any(why), "{texts:?}");
    assert!(screen.draws("here-retry"));
    assert!(!screen.draws("here-show"));
}

#[test]
fn on_a_phone_every_page_has_a_title_row_and_a_secrets_back_shows_the_list() {
    let mut screen = Screen::at_the_list();
    assert!(!screen.draws("secrets-page"));
    screen.cx.simulate_touch(true);
    screen.runs();
    assert!(screen.draws("secrets-page-title"));
    assert!(!screen.draws("secrets-page-back"), "the first page");
    assert_eq!(screen.cx.back_handler(), None);
    screen.presses("secret-github");
    assert!(!screen.draws("secrets-list"), "{:?}", screen.cx.texts());
    screen.cx.simulate_back();
    screen.runs();
    assert!(screen.draws("secrets-list"), "{:?}", screen.cx.texts());
    screen.presses("secret-github");
    screen.presses("secrets-page-back");
    assert!(screen.draws("secrets-list"), "{:?}", screen.cx.texts());
}

#[test]
fn on_a_phone_back_from_a_secret_returns_to_the_list_it_was_picked_on() {
    let mut screen = Screen::at_the_list();
    screen.cx.simulate_touch(true);
    screen.runs();
    screen.presses("secret-github");
    screen.presses("secrets-page-back");
    assert_eq!(screen.last_visit(), Some(Navigation::Replace(Vec::new())));
}

#[test]
fn on_a_phone_back_from_a_notices_secret_is_the_phones_and_the_list_is_named_beside_it() {
    let mut screen = Screen::at("github");
    screen.cx.simulate_touch(true);
    screen.runs();
    screen.presses("secrets-page-back");
    assert_eq!(screen.last_visit(), Some(Navigation::Back));
    assert!(!screen.draws("secrets-list"), "{:?}", screen.cx.texts());
    screen.presses("secrets-page-list");
    assert_eq!(screen.last_visit(), Some(Navigation::Visit(Vec::new())));
    assert!(screen.draws("secrets-list"), "{:?}", screen.cx.texts());
}

#[test]
fn a_secret_picked_on_the_list_the_view_opened_on_is_a_visit_over_it() {
    let mut screen = Screen::at_the_list();
    let steps = |screen: &Screen| screen.cx.host().requests::<HostNavigate>();
    let before = steps(&screen).len();
    screen.cx.open::<Secrets>();
    screen.told(Some(screen.who));
    screen.presses("secret-github");
    let place = format!("secret/{}/github", screen.who).into_bytes();
    assert_eq!(steps(&screen)[before..], [Navigation::Visit(place)]);
}

#[test]
fn a_secret_is_a_place_of_the_windows_history_and_no_other_account_opens_it_there() {
    let mut screen = Screen::at_the_list();
    let owner = screen.who;
    screen.presses("secret-github");
    let place = format!("secret/{owner}/github").into_bytes();
    let visit = Navigation::Visit(place.clone());
    assert_eq!(screen.last_visit(), Some(visit));
    screen.cx.host().stream::<HostReturn>().send(Vec::new());
    screen.runs();
    assert_eq!(screen.last_visit(), Some(Navigation::Replace(Vec::new())));
    screen.cx.host().stream::<HostReturn>().send(place.clone());
    screen.runs();
    assert_eq!(screen.last_visit(), Some(Navigation::Replace(place)));

    let kevin = screen.net.person("Kevin");
    screen.becomes(kevin);
    assert!(!screen.draws("secret-detail"), "{:?}", screen.cx.texts());
    screen.sees(&["github isn't shared with you"]);
    assert!(!screen.draws("here-show"));
}

#[test]
fn a_typed_value_is_never_put_for_another_secret() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-github");
    screen.presses("secret-put-new");
    screen.cx.simulate_input("secret-value", TOKEN);
    screen.presses("secret-aws");
    screen.presses("secret-put-new");
    let put = screen.cx.interactivity("secret-put");
    assert!(put.on_click.is_none(), "nothing was typed for aws");
    screen.cx.simulate_input("secret-value", "aws_token");
    screen.presses("secret-put");
    assert!(screen.has_a_value("aws"));
    assert!(!screen.has_a_value("github"));
    screen.presses("here-show");
    assert_eq!(screen.value(), "aws_token");
}

#[test]
fn the_last_accounts_secrets_are_gone_before_the_next_ones_are_read() {
    let mut screen = Screen::at_the_list();
    screen.sees(&["github"]);
    let kevin = screen.net.person("Kevin");
    screen.cx.host().never::<Asked<secrets::Secrets>>();
    screen.becomes(kevin);
    screen.sees_none_of(&["github"]);
    assert!(screen.cx.is_reading(say!(loading)));
}

#[test]
fn a_value_one_account_was_putting_is_not_sent_by_the_next() {
    let mut screen = Screen::at("github");
    let (owner, kevin) = (screen.who, screen.net.person("Kevin"));
    screen.presses("secret-put-new");
    screen.cx.simulate_input("secret-value", TOKEN);
    screen.cx.host().never::<Asked<secrets::Secrets>>();
    screen.presses("secret-put");
    screen.becomes(kevin);
    screen.hears(answered);
    screen.cx.host().answer_held::<Asked<secrets::Secrets>>();
    screen.runs();
    screen.who = owner;
    assert!(!screen.has_a_value("github"));
}

#[test]
fn a_typed_value_waits_for_its_account_to_be_told_again() {
    let mut screen = Screen::at("github");
    let key = screen.cx.host().stream::<WatchKey>();
    key.send(KeyState::Open("0102".into()));
    screen.presses("secret-put-new");
    screen.cx.simulate_input("secret-value", TOKEN);
    screen.told(None);
    assert!(screen.draws("secrets-nobody"), "{:?}", screen.cx.texts());
    assert!(!screen.draws("secret-detail"));
    screen.told(Some(screen.who));
    screen.presses("secret-put");
    assert!(screen.has_a_value("github"), "{:?}", screen.cx.texts());
}

#[test]
fn a_link_opened_before_an_account_is_told_opens_its_secret_once_one_is() {
    let mut screen = Screen::at("github");
    let route = format!("secret/{}/github", screen.who);
    screen.cx.open::<Secrets>();
    screen.told(None);
    screen.goes(&route);
    assert!(!screen.draws("secret-detail"));
    screen.told(Some(screen.who));
    assert!(screen.draws("secret-detail"), "{:?}", screen.cx.texts());
}

#[test]
fn a_refusal_that_lands_on_another_secret_names_the_one_it_is_of() {
    let mut screen = Screen::at("github");
    screen.cx.host().never::<Submit<secrets::Secrets>>();
    screen.puts(TOKEN);
    screen.presses("secret-aws");
    screen.refuses("too long");
    screen.cx.host().answer_held::<Submit<secrets::Secrets>>();
    screen.runs();
    let texts = screen.cx.texts();
    let said = texts.iter().find(|text| text.contains("oo long"));
    let names_it = said.is_some_and(|said| said.starts_with("github: "));
    assert!(names_it, "{said:?}");
    assert!(screen.cx.lies_over_content("secrets-refused"));
    screen.presses("secrets-refused-dismiss");
    assert!(!screen.draws("secrets-refused"));
}

#[test]
fn a_value_that_is_not_saved_or_not_shown_says_why_there_until_it_is_asked_again_or_left() {
    let mut screen = Screen::at("github");
    screen.puts(TOKEN);
    screen.hears(|query, net| match query {
        Query::Copy { .. } => Err(Error::new("unavailable", "no copy came")),
        query => answered(query, net),
    });
    screen.presses("here-show");
    screen.sees(&["no copy came"]);
    assert!(!screen.cx.lies_over_content("here-unopened"));
    let net = screen.net.clone();
    let host = screen.cx.host();
    host.handle::<Asked<secrets::Secrets>>(move |query| answered(query, &net));
    screen.presses("here-show");
    assert_eq!(screen.value(), TOKEN);
    screen.sees_none_of(&["no copy came"]);

    screen.refuses("too long");
    screen.puts("ghp_new");
    screen.says_here("too long");
    let typed = screen.cx.field_text("secret-value");
    assert_eq!(typed.as_deref(), Some("ghp_new"));
    screen.presses("secret-put-cancel");
    screen.presses("secret-put-new");
    screen.sees_none_of(&["too long"]);
}

#[test]
fn a_secret_made_after_its_form_was_left_takes_no_form_opened_since() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-new");
    screen.types_a_new("npm", "npm_token");
    screen.cx.host().never::<OpBulk>();
    screen.presses("secret-make");
    screen.presses("secret-aws");
    screen.presses("secret-new");
    screen.types_a_new("npm", "pypi_token");
    screen.cx.simulate_submit("secret-new-value");
    screen.bulks_again();
    assert!(screen.has_a_value("npm"));
    let typed = screen.cx.field_text("secret-new-value");
    assert_eq!(typed.as_deref(), Some("pypi_token"));
    screen.sees(&["The aws token"]);
}

#[test]
fn a_list_that_is_refused_and_a_secret_that_is_gone_say_so() {
    let mut screen = Screen::at_the_list();
    let refused = |query: Query, net: &Network| match query {
        Query::Refs { .. } => Err(Error::new("unauthorized", "not yours to read")),
        query => answered(query, net),
    };
    screen.hears(refused);
    let route = format!("secret/{}/never-made", screen.who);
    screen.opens(&route);
    let said = words::unread(say!(could_not_load_your_secrets), "not yours to read");
    screen.sees(&[&said]);
    let net = screen.net.clone();
    let answers = move |query| answered(query, &net);
    let host = screen.cx.host();
    host.handle::<Asked<secrets::Secrets>>(answers);
    screen.presses("secrets-retry");
    assert!(screen.draws("secret-github"), "{:?}", screen.cx.texts());
    screen.sees(&[say!(secret_not_found)]);
}

#[test]
fn secrets_past_the_first_page_are_read_when_asked_for() {
    let net = network();
    for made in 0..=read::PAGE {
        makes(&net, net.me(), &format!("s{made:02}"));
    }
    let mut screen = Screen::open(&net, net.me(), "");
    assert!(screen.draws("secret-s00"));
    assert!(!screen.draws("secret-s50"));
    screen.sees(&[say!(select_a_secret)]);
    screen.presses("secrets-more");
    assert!(screen.draws("secret-s00"));
    assert!(screen.draws("secret-s50"));
    assert!(!screen.draws("secrets-more"));
}

#[test]
fn with_none_open_the_pane_says_there_are_none_only_of_an_empty_list() {
    let screen = Screen::at_the_list();
    screen.sees(&["aws", say!(select_a_secret)]);
    screen.sees_none_of(&[say!(no_secrets_yet)]);

    let net = network();
    let mut screen = Screen::open(&net, net.me(), "");
    screen.sees(&[say!(no_secrets_yet)]);
    screen.sees_none_of(&[say!(select_a_secret)]);
    let hints = |screen: &Screen| {
        let texts = screen.cx.texts();
        let hint = |text: &&String| *text == say!(store_a_password_or_key);
        texts.iter().filter(hint).count()
    };
    assert_eq!(hints(&screen), 1, "said once beside the list");
    screen.cx.simulate_resize(390., 844.);
    screen.runs();
    assert_eq!(hints(&screen), 1, "said in the list alone");
}

#[test]
fn a_new_secret_is_its_name_its_value_and_what_it_is_for_made_by_one_press() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-new");
    let cx = &mut screen.cx;
    cx.simulate_input(say!(name_like_github), "npm");
    cx.simulate_input(say!(description_optional), "publishes the package");
    screen.runs();
    assert!(!screen.may_press("secret-make"), "it has no value yet");
    screen.cx.simulate_input(say!(paste_a_value), TOKEN);
    screen.runs();
    screen.presses("secret-make");
    assert!(!screen.draws("secret-new-name"));
    screen.sees(&["publishes the package", say!(only_you)]);
    screen.presses("here-show");
    assert_eq!(screen.value(), TOKEN);
}

#[test]
fn what_is_typed_as_a_value_is_in_nothing_the_app_keeps_of_the_view() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-new");
    screen.types_a_new("npm", TOKEN);
    let kept = screen.cx.snapshot().unwrap();
    let holds = |text: &str| kept.windows(text.len()).any(|at| at == text.as_bytes());
    assert!(holds("npm"));
    assert!(!holds(TOKEN));
}

#[test]
fn a_new_secret_that_is_refused_is_not_made_and_keeps_what_was_typed() {
    let mut screen = Screen::at_the_list();
    let host = screen.cx.host();
    host.refuse::<KeyMls>("unavailable", "the key store is locked");
    screen.opens("");
    screen.presses("secret-new");
    screen.types_a_new("npm", TOKEN);
    screen.presses("secret-make");
    let told = screen.heard("secrets-refused-told");
    let why = told.is_some_and(|(_, said)| said.contains("key store is locked"));
    assert!(why, "{:?}", screen.cx.texts());
    assert!(!screen.draws("secret-npm"));
    let typed = screen.cx.field_text("secret-new-value");
    assert_eq!(typed.as_deref(), Some(TOKEN));
    assert!(screen.may_press("secret-make"));
}

#[test]
fn the_list_is_one_tab_stop_and_enter_opens_the_secret_the_arrows_are_at() {
    let mut screen = Screen::at_the_list();
    screen.cx.simulate_focus("secrets-rows");
    screen.cx.simulate_key_down("secrets-rows", "down");
    let met = &screen.cx.interactivity("secret-github").aria;
    assert!(met.active_descendant);
    assert_eq!(met.label.as_deref(), Some("github. The github token"));
    screen.cx.simulate_key_down("secrets-rows", "enter");
    screen.runs();
    let at = screen.focused();
    assert_eq!(at, "secrets-rows", "the next one is an arrow away");
    let told = (Role::Status, "github".to_owned());
    assert_eq!(screen.heard("secrets-opened-told"), Some(told));
    screen.cx.simulate_tab(true);
    assert_eq!(screen.focused(), "secret-new");
}

#[test]
fn a_secret_is_made_and_its_value_replaced_with_the_keys_alone() {
    let mut screen = Screen::at_the_list();
    screen.by_key("secret-new");
    assert_eq!(screen.focused(), "secret-new-name");
    screen.types_a_new("npm", "npm_token");
    screen.sits();
    screen.cx.simulate_submit("secret-new-value");
    screen.runs();
    assert!(screen.has_a_value("npm"));
    assert_eq!(screen.focused(), "secret-put-new");
    screen.by_key("secret-put-new");
    assert_eq!(screen.focused(), "secret-value");
    screen.by_key("secret-put-cancel");
    assert_eq!(screen.focused(), "secret-put-new");
    screen.by_key("secret-put-new");
    screen.cx.simulate_input("secret-value", "npm_new");
    screen.by_key("secret-put");
    assert_eq!(screen.focused(), "secret-put-new");
    screen.by_key("here-show");
    assert_eq!(screen.value(), "npm_new");
}

#[test]
fn what_a_press_opens_to_be_typed_in_has_the_keys() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-new");
    assert_eq!(screen.focused(), "secret-new-name");
    screen.types_a_new("npm", "npm_token");
    screen.presses("secret-make");
    screen.presses("secret-put-new");
    assert_eq!(screen.focused(), "secret-value");
}

#[test]
fn a_secret_that_is_made_late_leaves_the_keys_where_the_person_went_on() {
    let mut screen = Screen::at_the_list();
    screen.cx.simulate_resize(1180., 760.);
    screen.runs();
    screen.by_key("secret-new");
    screen.types_a_new("npm", "npm_token");
    screen.cx.host().never::<OpBulk>();
    screen.by_key("secret-make");
    let press = MouseDownEvent::default();
    screen.cx.simulate_mouse_down("secrets-rows", press);
    assert_eq!(screen.focused(), "secrets-rows");
    screen.bulks_again();
    assert!(screen.draws("secret-put-new"), "{:?}", screen.cx.texts());
    assert_eq!(screen.focused(), "secrets-rows");
}

#[test]
fn a_name_the_reader_has_already_is_said_at_once_to_be_theirs() {
    let mut screen = Screen::at_the_list();
    screen.by_key("secret-new");
    screen.types_a_new("github", TOKEN);
    screen.by_key("secret-make");
    let told = screen.heard("secrets-refused-told");
    let why = "You already have a secret named github.".to_owned();
    screen.says_here(&why);
    assert_eq!(told, Some((Role::Alert, why.clone())));
    screen.presses("secret-new-cancel");
    screen.presses("secret-new");
    screen.sees_none_of(&[&why]);
}

#[test]
fn a_secret_is_drawn_once_with_how_its_value_stands() {
    let mut screen = Screen::at_the_list();
    let net = screen.net.clone();
    let host = screen.cx.host();
    host.handle_or_hold::<Asked<secrets::Secrets>>(move |query| match query {
        Query::Standing { .. } => None,
        query => Some(answered(query, &net)),
    });
    screen.presses("secret-github");
    let texts = screen.cx.texts();
    assert!(screen.cx.is_reading(say!(loading)), "{texts:?}");
    assert!(!screen.draws("secret-put-new"), "{texts:?}");
    screen.hears(answered);
    screen.cx.host().answer_held::<Asked<secrets::Secrets>>();
    screen.runs();
    screen.sees(&[say!(no_value_yet), say!(add_value)]);
}

#[test]
fn a_secret_is_deleted_only_once_its_owner_agreed_and_the_list_is_shown() {
    for touch in [false, true] {
        let mut screen = Screen::at_the_list();
        screen.cx.simulate_touch(touch);
        screen.runs();
        screen.presses("secret-github");
        screen.presses("secret-delete");
        screen.sees(&["Delete github?", "This can't be undone."]);
        screen.presses("secret-delete-no");
        screen.sees_none_of(&["Delete github?"]);
        screen.presses("secret-delete");
        screen.presses("secret-delete-yes");
        assert!(!screen.draws("secret-detail"), "touch {touch}");
        assert!(!screen.draws("secret-github"), "touch {touch}");
        assert!(screen.draws("secret-aws"), "touch {touch}");
        assert_eq!(screen.last_visit(), Some(Navigation::Replace(Vec::new())));
        let told = (Role::Status, "github deleted".to_owned());
        assert_eq!(screen.heard("secrets-opened-told"), Some(told));
        screen.presses("secret-aws");
        let told = (Role::Status, "aws".to_owned());
        assert_eq!(screen.heard("secrets-opened-told"), Some(told));
    }
}

#[test]
fn a_secret_is_deleted_with_the_keys_alone() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-github");
    screen.by_key("secret-delete");
    assert_eq!(screen.focused(), "secret-delete-yes");
    screen.by_key("secret-delete-no");
    assert_eq!(screen.focused(), "secret-delete");
    screen.by_key("secret-delete");
    screen.by_key("secret-delete-yes");
    assert!(!screen.draws("secret-github"));
    assert_eq!(screen.focused(), "secret-new");
}

#[test]
fn a_deletion_that_is_refused_leaves_the_secret_and_its_question() {
    let mut screen = Screen::at("github");
    screen.refuses("no answer");
    screen.presses("secret-delete");
    screen.presses("secret-delete-yes");
    let told = screen.heard("secrets-refused-told");
    let why = "Couldn't delete github: no answer".to_owned();
    screen.says_here(&why);
    assert_eq!(told, Some((Role::Alert, why.clone())));
    assert!(screen.draws("secret-detail"));
    assert!(screen.may_press("secret-delete-yes"));
    screen.presses("secret-delete-no");
    screen.presses("secret-delete");
    screen.sees_none_of(&[&why]);
}

#[test]
fn a_deletion_that_lands_late_leaves_the_secret_opened_since() {
    let mut screen = Screen::at("github");
    screen.cx.host().never::<Submit<secrets::Secrets>>();
    screen.presses("secret-delete");
    screen.presses("secret-delete-yes");
    screen.presses("secret-aws");
    screen.sends_again();
    assert!(!screen.draws("secret-github"));
    screen.sees(&["The aws token"]);
}

#[test]
fn a_new_secret_waits_for_its_name_and_can_be_left() {
    let mut screen = Screen::at_the_list();
    screen.presses("secret-new");
    screen.presses("secret-new-cancel");
    assert!(!screen.draws("secret-new-name"));
}

#[test]
fn a_pane_with_no_room_for_both_shows_the_list_and_what_is_open_one_at_a_time() {
    let mut screen = Screen::at_the_list();
    screen.cx.simulate_resize(353., 600.);
    screen.presses("secret-github");
    assert!(!screen.draws("secrets-list"), "{:?}", screen.cx.texts());
    screen.presses("secrets-page-back");
    assert!(screen.draws("secrets-list"), "{:?}", screen.cx.texts());
    screen.presses("secret-github");
    screen.cx.simulate_resize(900., 600.);
    screen.runs();
    assert!(screen.draws("secrets-list"), "beside it where both fit");
    assert!(!screen.draws("secrets-page-back"));

    screen.cx.simulate_touch(true);
    screen.cx.simulate_resize(125., 270.);
    screen.runs();
    assert_eq!(screen.cx.cut(), Vec::<String>::new());
}

#[test]
fn whoever_only_reads_is_told_so_and_led_to_no_account() {
    let mut screen = Screen::at_the_list();
    screen.cx.open::<Secrets>();
    screen.told(None);
    assert!(screen.cx.is_reading(say!(loading)));
    let key = screen.cx.host().stream::<WatchKey>();
    key.send(KeyState::Absent);
    screen.runs();
    screen.sees(&["You can only read here."]);
    assert!(!screen.draws("secrets-nobody-account"));
}
