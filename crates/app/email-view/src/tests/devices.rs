//! A person's new device beside one that reads their mail already, with Email open on the new one
//! alone: the app of the older one runs Email's notifier and nothing else of it.
use super::*;
use crate::notifier::EmailDevices;
use view::methods::KeepDevice;
use view::testing::TestNotifier;

/// An app Email isn't open in, on the device that keeps `member` and signs by `key`.
struct Unopened {
    net: Network,
    key: Vec<u8>,
    notifier: TestNotifier<EmailDevices>,
}

impl Unopened {
    fn on(net: &Network, key: &[u8], member: &KeptMember) -> Unopened {
        let notifier = TestNotifier::new();
        net.back(&notifier.host());
        member.answers(&notifier.host());
        Unopened {
            net: net.clone(),
            key: key.to_vec(),
            notifier,
        }
    }

    fn starts(&mut self) {
        self.net.sign_with(&self.key);
        self.notifier.start();
        self.notifier.host().stream::<HostSession>().send(Session {
            chain_id: self.net.chain_id(),
            ..self.net.session()
        });
        self.runs();
    }

    fn runs(&mut self) {
        self.net.sign_with(&self.key);
        self.notifier.run_until_parked();
    }

    fn sent(&self) -> usize {
        self.notifier.host().requests::<KeepDevice>().len()
    }
}

/// Mail one device reads, that device with Email closed, and a new key of the same person.
fn read_on_another_device() -> (Network, Unopened, Vec<u8>) {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    let net = desk.net.clone();
    let older = Unopened::on(&net, &net.key_of(net.me()), &desk.member);
    let new = net.another_key(net.me());
    (net, older, new)
}

fn group_of(net: &Network) -> Option<identity_contract::DeviceGroup> {
    let asked = identity_contract::Query::DeviceGroup {
        program: PROGRAM.into(),
        account: net.me(),
    };
    match net.query(identity_contract::PROGRAM, &asked).unwrap() {
        identity_contract::Reply::DeviceGroup(group) => group,
        other => panic!("{other:?}"),
    }
}

fn starts_of(net: &Network) -> Option<u64> {
    group_of(net).map(|group| group.generation)
}

fn devices_in(net: &Network) -> Vec<Vec<u8>> {
    let leaves = group_of(net).unwrap().leaves.into_iter().flatten();
    leaves.map(|leaf| leaf.key).collect()
}

#[test]
fn a_new_device_opens_the_mail_as_the_older_one_lets_it_in_with_email_closed() {
    let (net, mut older, new) = read_on_another_device();
    net.sign_with(&new);
    let mut phone = Desk::on(net.clone(), net.a_member());
    phone.goes("1");
    phone.sees(say!(open_email_where_you_read));
    assert!(!phone.cx.has_text("Invoice for December"));
    assert_eq!(starts_of(&net), Some(0), "it puts nobody out");

    older.starts();
    net.sign_with(&new);
    phone.cx.run_until_parked();
    phone.sees("Invoice for December");
    assert_eq!(starts_of(&net), Some(0));
}

#[test]
fn a_new_device_opens_the_mail_at_once_where_both_apps_ran_before_email_was_opened() {
    let (net, mut older, new) = read_on_another_device();
    let member = net.a_member();
    let mut newer = Unopened::on(&net, &new, &member);
    newer.starts();
    older.starts();
    newer.runs();

    net.sign_with(&new);
    let mut phone = Desk::on(net, member);
    phone.goes("1");
    phone.sees("Invoice for December");
}

#[test]
fn until_a_new_device_read_the_key_no_mail_is_called_closed_to_it() {
    let (net, mut older, new) = read_on_another_device();
    let member = net.a_member();
    let mut newer = Unopened::on(&net, &new, &member);
    newer.starts();
    older.starts();
    newer.runs();

    net.sign_with(&new);
    let mut phone = Desk::unopened(net, member);
    phone.waits_for::<conversations::Conversations>();
    phone.opens_email();
    phone.goes("1");
    assert_eq!(phone.cx.reading(), ["Reading. unread"]);
    phone.sees(&design::clock(phone.mail(1).kept.time));
    let tab = phone.cx.style("email-tab-all");
    assert_eq!(tab.flex_shrink, Some(0.), "a long list squeezes none");
    assert!(!phone.says_it_cant_open(), "{:?}", phone.cx.texts());
    phone.goes("1/1");
    assert!(phone.cx.is_reading("Reading"));
    assert!(!phone.says_it_cant_open(), "{:?}", phone.cx.texts());
    phone.answers::<conversations::Conversations>();
    phone.sees("Hello,\nWhere do I find my invoice?");
    phone.goes("1");
    phone.sees("Invoice for December");
}

#[test]
fn an_address_whose_key_is_still_read_hides_no_mail_of_another() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    let net = desk.net.clone();
    let (old, new) = (net.key_of(net.me()), net.another_key(net.me()));
    net.sign_with(&new);
    let mut phone = Desk::on(net.clone(), net.a_member());
    net.sign_with(&old);
    desk.cx.run_until_parked();
    net.sign_with(&new);
    phone.cx.run_until_parked();
    phone.goes("");
    phone.sees("Invoice for December");
    phone.waits_for::<conversations::Conversations>();

    net.sign_with(&old);
    desk.opens("billing@example.org");
    let refund = MAIL.replace("Invoice", "Refund");
    desk.comes_to("billing@example.org", 2, &refund);

    net.sign_with(&new);
    phone.opens_email();
    phone.goes("");
    phone.sees("Invoice for December");
    assert_eq!(phone.cx.reading(), ["Reading. billing. unread"]);
    assert!(!phone.says_it_cant_open(), "{:?}", phone.cx.texts());

    phone.clicks("email-search-open");
    phone.cx.simulate_input("email-search", "refund");
    phone.cx.run_until_parked();
    assert!(!phone.cx.has_text("No mail matches"));
    assert!(phone.cx.is_reading("Reading"), "{:?}", phone.cx.texts());
    phone.answers::<conversations::Conversations>();
    phone.sees("Refund for December");
}

/// Two apps go on in turn, each as often as it may have something to do, with nobody looking.
fn both_go_on(one: &mut Desk, other: &mut Desk) {
    for _ in 0..5 {
        one.cx.run_until_parked();
        other.cx.run_until_parked();
    }
}

#[test]
fn a_computer_and_its_copy_put_each_other_out_of_the_mail_at_a_press_alone() {
    let net = network();
    let member = net.a_member();
    let copied = member.copied();
    let mut first = Desk::on(net.clone(), member);
    first.goes("");
    first.opens(ADDRESS);
    first.comes(1, MAIL);
    let mut copy = Desk::on(net.clone(), copied);
    copy.goes("1");
    assert_eq!(starts_of(&net), Some(1), "opening Email is a press");

    both_go_on(&mut first, &mut copy);
    let height = net.height();
    both_go_on(&mut first, &mut copy);
    assert_eq!((starts_of(&net), net.height()), (Some(1), height));
    first.sees("Invoice for December");

    let taken = say!(another_device_has_the_same_key);
    first.opens_email();
    both_go_on(&mut first, &mut copy);
    assert_eq!(starts_of(&net), Some(2));
    copy.sees(taken);

    let host = copy.cx.host();
    host.never::<KeepDevice>();
    copy.clicks("email-lock-open");
    let pressed = copy.cx.interactivity("email-lock-open");
    assert!(pressed.aria.busy, "the press is seen until it is through");
    let submits = net.clone();
    host.handle::<KeepDevice>(move |op| {
        let op: identity_contract::Op = abi::decode(&op).unwrap();
        let output = submits.submit(submits.me(), identity_contract::PROGRAM, &op)?;
        Ok(view::testing::applied(output))
    });
    host.answer_held::<KeepDevice>();
    both_go_on(&mut first, &mut copy);
    assert_eq!(starts_of(&net), Some(3));
    assert!(!copy.cx.has_text(taken), "{:?}", copy.cx.texts());
}

#[test]
fn an_app_with_email_closed_sends_nothing_where_no_other_device_waits() {
    let net = network();
    let key = net.key_of(net.me());
    let mut nobodys = Unopened::on(&net, &key, &net.a_member());
    nobodys.starts();
    assert_eq!((nobodys.sent(), starts_of(&net)), (0, None));

    let (_net, mut alone, _new) = read_on_another_device();
    alone.starts();
    assert_eq!(alone.sent(), 0, "the new key has no device in Email yet");
}

#[test]
fn the_one_device_left_puts_a_removed_one_out_with_email_closed() {
    let (net, mut older, new) = read_on_another_device();
    let mut newer = Unopened::on(&net, &new, &net.a_member());
    newer.starts();
    older.starts();
    newer.runs();
    assert_eq!(devices_in(&net).len(), 2);

    net.sign_with(&older.key);
    let remove = identity_contract::Op::RemoveKey {
        account: net.me(),
        key: new,
    };
    net.submit(net.me(), identity_contract::PROGRAM, &remove)
        .unwrap();
    older.runs();
    assert_eq!(devices_in(&net), [older.key.clone()]);
    assert_eq!(starts_of(&net), Some(0), "the group goes on");
}

#[test]
fn an_app_that_signs_only_what_its_person_sees_is_asked_nothing() {
    let (net, mut older, new) = read_on_another_device();
    net.sign_with(&new);
    let _phone = Desk::on(net.clone(), net.a_member());
    older.notifier.host().is_older_than::<KeepDevice>();
    older.starts();
    assert_eq!(older.sent(), 0);
}
