//! A person's new device beside one that reads their mail already, with Email open on the new one alone, and
//! an app whose encryption's code has no answer yet, or none at all.
use view::methods::{AskDevice, refusal};

use super::*;

/// An app Email isn't open in, on the device that keeps `member` and signs by `key`.
pub(super) struct Unopened {
    net: Network,
    key: Vec<u8>,
    member: KeptMember,
    kept: Option<FakeHost>,
    unseen: Option<Unseen>,
}

impl Unopened {
    pub(super) fn on(net: &Network, key: &[u8], member: &KeptMember) -> Unopened {
        Unopened {
            net: net.clone(),
            key: key.to_vec(),
            member: member.clone(),
            kept: None,
            unseen: None,
        }
    }

    pub(super) fn after(self, host: FakeHost) -> Unopened {
        Unopened {
            kept: Some(host),
            ..self
        }
    }

    pub(super) fn runs(&mut self) {
        self.net.sign_with(&self.key);
        let started = || Unseen::on(&self.net, &self.member, self.kept.as_ref());
        self.unseen.get_or_insert_with(started).run_until_parked();
    }
}

#[test]
fn a_new_device_opens_the_mail_as_its_accounts_key_comes_to_it() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    let net = desk.net.clone();
    net.sign_with(&net.another_key(net.me()));
    let mut phone = Desk::unopened(net.clone(), net.a_member(), None);
    phone.unseen.keys.has(1, false);
    phone.opens_email();
    phone.goes("1");
    phone.sees(say!(open_app_where_you_read));
    assert!(!phone.cx.has_text("Invoice for December"));

    phone.unseen.keys.has(1, true);
    phone.settles();
    phone.sees("Invoice for December");
    assert!(!phone.says_it_cant_open(), "{:?}", phone.cx.texts());
    phone.goes("1/1");
    phone.sees("Hello,\nWhere do I find my invoice?");
}

#[test]
fn a_mail_under_a_later_key_opens_once_that_one_comes_too() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    desk.goes("1");
    desk.sees("Invoice for December");
    let (net, me) = (desk.net.clone(), desk.net.me());
    desk.unseen.keys.has(2, false);
    owns(&net, Own::LosesADevice(me));
    owns(&net, Own::Makes(me));
    a_moved_key_is_heard_of(&net);
    Device::of(&net, me).pays();

    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.sees("Invoice for December");
    desk.sees(say!(open_app_where_you_read));
    assert!(!desk.cx.has_text("Refund for December"));
    desk.unseen.keys.has(2, true);
    desk.settles();
    desk.sees("Refund for December");
}

#[test]
fn mail_from_before_a_reader_came_opens_once_another_brings_its_key_though_newer_mail_is_open() {
    let net = network();
    let (me, mina, jun) = (net.me(), net.person("Mina Park"), net.person("Jun"));
    let brings = |account| Device::of(&net, account).pays();
    let does = |op: Op| net.submit(me, PROGRAM, &op).unwrap();
    owns(&net, Own::Makes(mina));
    owns(&net, Own::Makes(jun));
    does(Op::Open {
        address: ADDRESS.to_owned(),
        readers: vec![mina, jun],
    });
    brings(mina);
    comes_to(&net, ADDRESS, 1, MAIL);
    does(Op::SetReaders {
        mailbox: 1,
        readers: vec![jun, me],
    });

    let mut desk = Desk::on(net.clone(), net.a_member());
    desk.goes("1");
    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.sees("Refund for December");
    assert!(!desk.cx.has_text("Invoice for December"));
    brings(jun);
    desk.settles();
    desk.sees("Invoice for December");
}

#[test]
fn until_encryptions_code_answers_no_mail_is_called_closed_or_missing() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    let host = desk.cx.host();
    host.never::<AskDevice>();
    desk.opens_email();
    for route in ["1", "1/1"] {
        desk.goes(route);
        assert!(desk.cx.is_reading("Reading"), "{:?}", desk.cx.texts());
        assert!(!desk.says_it_cant_open(), "{:?}", desk.cx.texts());
    }
    desk.goes("1");
    desk.clicks("email-search-open");
    desk.cx.simulate_input("email-search", "invoice");
    desk.settles();
    assert!(!desk.cx.has_text("No mail matches"));

    desk.unseen.keys.answers(&host, PROGRAM);
    host.answer_held::<AskDevice>();
    desk.settles();
    desk.sees("Invoice for December");
    desk.goes("1/1");
    desk.sees("Hello,\nWhere do I find my invoice?");
}

#[test]
fn an_app_too_old_for_the_key_says_so_in_place_of_waiting() {
    let mut desk = Desk::with_an_address();
    desk.comes(1, MAIL);
    let host = desk.cx.host();
    host.refuse::<AskDevice>(refusal::UNKNOWN_REQUEST, "this app knows no such request");
    desk.opens_email();
    desk.goes("1");
    desk.sees(say!(this_app_cant_open_sealed));
}
