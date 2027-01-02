//! An address whose key its readers' devices posted in the mailbox's own sealed conversation, before the
//! program at the role `encryption` kept it: Email opens that mail and brings the key to who reads it.
use super::devices::Unopened;
use super::*;
use conversations_contract::Address;
use conversations_sealed::{Ended, Post, Posted, keep_account};
use email_contract::{Keyring, MailboxKey, Stamp};
use email_sealed::{Mailboxes, Slot, place};
use mls_view::ready;
use program::MockHost;
use store::Map;
use view::View;

type OfItsOwn = Mailboxes<crate::member::InApp>;

/// A mailbox as email keeps it: its address, who reads it, its own last key with who had that by how
/// many devices were gone, and when it was opened.
type Row = (String, Vec<u64>, Option<MailboxKey>, Vec<(u64, u64)>, Stamp);
const MAILBOXES: Map<u64, Row> = Map::new("b/");

const SECRET: [u8; KEY] = [6; KEY];

/// Email as it was, as far as it made a mailbox's key.
struct OlderEmail;

impl Notifier for OlderEmail {
    const NAME: &'static str = "Email";
    const CAPABILITIES: &'static [prelude::Capability] = <Email as View>::CAPABILITIES;

    fn new(_: &mut prelude::Context<Self>) -> Self {
        Self
    }
}

async fn made_a_key(host: prelude::Host, me: u64, key: Vec<u8>) -> Result<(), Error> {
    let slot: Slot<crate::member::InApp> = Slot::default();
    let held = ready(&host, &slot, me).await?;
    let kept = keep_account::<OfItsOwn>(&host, &held, &key, true).await?;
    assert_eq!(kept, Ended::Within);
    let ring = Keyring {
        mailbox: 1,
        secrets: [(1, SECRET)].into(),
    };
    let post = Post {
        at: Address::of(email_contract::resource(PROGRAM, 1)),
        message_id: "key-1".into(),
        blocks: ring.blocks(),
        in_timeline: false,
        files: Vec::new(),
    };
    let at = place(1);
    conversations_sealed::seal_room::<OfItsOwn>(&host, &held, &at).await?;
    match conversations_sealed::post::<OfItsOwn>(&host, &held, &at, false, post).await? {
        Posted::Sent(sent) => sent.taken(),
        Posted::Unseated => panic!("a mailbox's conversation seats no two"),
    }
}

pub(super) fn read_before(net: &Network, member: &KeptMember) -> FakeHost {
    let (me, address) = (net.me(), ADDRESS.to_owned());
    let readers = vec![me];
    net.submit(me, PROGRAM, &Op::Open { address, readers })
        .unwrap();

    let mut older = TestNotifier::<OlderEmail>::new();
    net.back(&older.host());
    member.answers(&older.host());
    (older.host().stream::<HostSession>()).hold(session_of(net));
    older.start();
    let key = net.key_of(me);
    let landed = std::rc::Rc::new(std::cell::Cell::new(false));
    let lands = landed.clone();
    older.update(|_, cx| {
        let made = made_a_key(cx.host(), me, key);
        cx.land(made, move |_, made, _| {
            made.unwrap();
            lands.set(true);
        })
        .detach();
    });
    older.run_until_parked();
    assert!(landed.get(), "the key was posted");

    let host = net.host(PROGRAM);
    let ctx = host.exec(MockHost::env(PROGRAM));
    let mut row = MAILBOXES.get(&ctx, &1).unwrap().unwrap();
    row.2 = Some(MailboxKey {
        n: 1,
        public: public_of(SECRET),
        post: 1,
        generation: 0,
        epoch: 1,
        by: me,
    });
    row.3 = vec![(me, 0)];
    MAILBOXES.put(&ctx, &1, &row);
    comes_to(net, ADDRESS, 1, MAIL);
    older.host()
}

#[test]
fn mail_from_before_opens_and_a_device_let_in_since_opens_it_too() {
    let net = network();
    let member = net.a_member();
    let kept = read_before(&net, &member);
    let old = net.key_of(net.me());

    let mut desk = Desk::unopened(net.clone(), member, Some(&kept));
    desk.opens_email();
    desk.goes("1");
    desk.sees("Invoice for December");
    assert!(!desk.says_it_cant_open(), "{:?}", desk.cx.texts());
    let mailbox = desk.mailbox();
    assert_eq!(mailbox.taking, Taking::Mail);
    assert!(
        mailbox.under.0.is_some(),
        "what comes next is under its key"
    );
    desk.comes(2, &MAIL.replace("Invoice", "Refund"));
    desk.sees("Refund for December");

    let new = net.another_key(net.me());
    net.sign_with(&new);
    let mut phone = Desk::on(net.clone(), net.a_member());
    net.sign_with(&old);
    desk.settles();
    net.sign_with(&new);
    phone.settles();
    phone.goes("1");
    phone.sees("Refund for December");
    phone.sees("Invoice for December");
    phone.goes("1/1");
    phone.sees("Hello,\nWhere do I find my invoice?");
}

fn makes_a_key_that_opens_nowhere(net: &Network, by: u64) {
    let copy = encryption::KeyCopy {
        account: by,
        under: 1,
        sealed: vec![0; encryption::COPY],
    };
    let made = encryption::Op::NewKey {
        thing: email_sealed::thing(1),
        over: None,
        public: encryption::Public {
            scheme: encryption::SCHEME.to_owned(),
            key: vec![7; encryption::PUBLIC],
        },
        copies: vec![copy],
        back: None,
    };
    net.submit(by, encryption::PROGRAM, &made).unwrap();
}

#[test]
fn the_keys_from_before_are_brought_under_the_next_key_where_one_never_opens() {
    let net = network();
    let member = net.a_member();
    let kept = read_before(&net, &member);
    let old = net.key_of(net.me());
    let new = net.another_key(net.me());
    makes_a_key_that_opens_nowhere(&net, net.me());
    let mut laptop = Unopened::on(&net, &old, &member).after(kept);
    laptop.runs();

    net.sign_with(&new);
    let mut phone = Desk::on(net.clone(), net.a_member());
    phone.goes("1");
    phone.sees("Invoice for December");
}

#[test]
fn a_device_with_email_closed_hands_the_keys_from_before_to_one_let_in_since() {
    let net = network();
    let member = net.a_member();
    let kept = read_before(&net, &member);
    let old = net.key_of(net.me());
    let new = net.another_key(net.me());
    let mut laptop = Unopened::on(&net, &old, &member).after(kept);

    net.sign_with(&new);
    let mut phone = Desk::on(net.clone(), net.a_member());
    phone.goes("1");
    assert!(!phone.cx.has_text("Invoice for December"));
    for _ in 0..3 {
        laptop.runs();
        net.sign_with(&new);
        phone.settles();
    }
    phone.sees("Invoice for December");
    phone.goes("1/1");
    phone.sees("Hello,\nWhere do I find my invoice?");
}
