//! The page closed on a device whose app runs: what its notifier does with nobody looking.
use identity_contract::Op as OfIdentity;
use mls::{KeyGroup, Query as OfMls, Reply};
use view::methods::{ChainHeads, Head, HostMethods, Hosted, SignForProgram, Submitted};
use view::testing::TestNotifier;

use super::*;
use crate::notifier::SharesTheKey;

/// The app on one device of the account, with the page closed.
pub(super) struct Closed {
    pub(super) net: Network,
    pub(super) key: Vec<u8>,
    pub(super) member: KeptMember,
    pub(super) notifier: TestNotifier<SharesTheKey>,
}

impl Closed {
    fn unstarted(net: &Network, key: Vec<u8>) -> Closed {
        let notifier = TestNotifier::new();
        let (host, member) = (notifier.host(), net.a_member());
        net.back(&host);
        net.signs_for(PROGRAM, &host);
        member.answers(&host);
        draws_random(&host);
        Closed {
            net: net.clone(),
            key,
            member,
            notifier,
        }
    }

    pub(super) fn started(net: &Network, key: Vec<u8>) -> Closed {
        let mut closed = Closed::unstarted(net, key);
        closed.starts();
        closed
    }

    fn starts(&mut self) {
        self.net.sign_with(&self.key);
        self.notifier.start();
        let session = signed_in(&self.net);
        (self.notifier.host().stream::<HostSession>()).send(session);
        self.runs();
    }

    pub(super) fn runs(&mut self) {
        self.net.sign_with(&self.key);
        self.notifier.run_until_parked();
    }

    fn hears_blocks(&mut self, heights: impl IntoIterator<Item = u64>) {
        let heads = self.notifier.host().stream::<ChainHeads>();
        for height in heights {
            heads.send(Head {
                height,
                time: 0,
                id: [0; 32],
            });
            self.runs();
        }
    }

    fn opens_the_page(&self) -> Screen {
        let mut page = Screen::kept_by(&self.net, self.key.clone(), self.member.clone());
        page.cx.host().share_store(&self.notifier.host());
        page.opens(Some(self.net.me()));
        page
    }
}

pub(super) fn signed_in(net: &Network) -> Session {
    Session {
        chain_id: net.chain_id(),
        ..net.session()
    }
}

fn group_of(net: &Network) -> KeyGroup {
    let account = net.me();
    match net.query(PROGRAM, &OfMls::Group { account }).unwrap() {
        Reply::Group(group) => group,
        other => panic!("{other:?}"),
    }
}

fn devices_in(net: &Network) -> Vec<Vec<u8>> {
    let seats = group_of(net).seats.unwrap();
    let leaves = seats.leaves.into_iter().flatten();
    leaves.map(|leaf| leaf.device).collect()
}

fn newest(net: &Network) -> (u32, bool) {
    let newest = group_of(net).newest.unwrap();
    (newest.version, newest.is_live)
}

/// A computer that has the key and a phone it brought in, with the page never opened on either.
pub(super) fn two_devices(net: &Network) -> (Closed, Closed) {
    let mut laptop = Closed::started(net, net.key_of(net.me()));
    let mut phone = Closed::started(net, net.another_key(net.me()));
    laptop.runs();
    phone.runs();
    (laptop, phone)
}

#[test]
fn a_new_phone_gets_the_key_where_the_page_was_never_opened() {
    let net = network();
    let (laptop, phone) = two_devices(&net);
    let both = [laptop.key.clone(), phone.key.clone()];
    assert_eq!(devices_in(&net), both);
    let height = net.height();
    phone.opens_the_page().sees(say!(this_device_has_your_key));
    assert_eq!(
        net.height(),
        height,
        "nothing was left for the page to send"
    );
}

fn takes_off(net: &Network, by: &Closed, lost: &Closed) {
    net.sign_with(&by.key);
    let gone = OfIdentity::RemoveKey {
        account: net.me(),
        key: lost.key.clone(),
    };
    net.submit(net.me(), identity_contract::PROGRAM, &gone)
        .unwrap();
}

#[test]
fn the_next_key_is_made_where_the_page_is_closed_once_a_phone_is_taken_off_the_account() {
    let net = network();
    let (mut laptop, phone) = two_devices(&net);
    takes_off(&net, &laptop, &phone);
    assert_eq!(newest(&net), (1, false));
    laptop.runs();
    assert_eq!(newest(&net), (2, true));
    assert_eq!(devices_in(&net), [laptop.key.clone()]);
}

#[test]
fn an_app_that_signs_nothing_unasked_leaves_it_all_to_the_page() {
    let net = network();
    let mut laptop = Closed::unstarted(&net, net.key_of(net.me()));
    let older = |()| Ok(Hosted::default());
    laptop.notifier.host().handle::<HostMethods>(older);
    laptop.starts();
    assert!(group_of(&net).devices.is_empty());
    let page = laptop.opens_the_page();
    page.sees(say!(this_device_has_your_key));
}

#[test]
fn a_refused_op_ends_the_pass_and_is_sent_no_second_time() {
    let net = network();
    let mut laptop = Closed::unstarted(&net, net.key_of(net.me()));
    let host = laptop.notifier.host();
    host.refuse::<SignForProgram>("unauthorized", "another program hands keys out here");
    laptop.starts();
    laptop.runs();
    assert_eq!(host.requests::<SignForProgram>().len(), 1);
    let logged = host.requests::<HostLog>();
    let why = "another program hands keys out here";
    assert!(logged.iter().any(|line| line.contains(why)), "{logged:?}");
}

#[test]
fn a_pass_that_no_node_answered_runs_again_once_one_does() {
    let net = network();
    let (mut laptop, phone) = two_devices(&net);
    let host = laptop.notifier.host();
    let sent = || host.requests::<SignForProgram>().len();
    let before = sent();
    takes_off(&net, &laptop, &phone);
    host.refuse::<SignForProgram>(refusal::STALE_CONNECTION, "network connection changed");
    laptop.runs();
    assert_eq!((sent(), newest(&net)), (before + 1, (1, false)));
    net.signs_for(PROGRAM, &host);
    laptop.hears_blocks(1..=2);
    assert_eq!((sent(), newest(&net)), (before + 2, (2, true)));
    laptop.runs();
    assert_eq!(sent(), before + 2);
}

#[test]
fn a_commit_in_doubt_is_made_again_only_once_no_block_can_carry_the_first() {
    let net = network();
    let (mut laptop, phone) = two_devices(&net);
    let host = laptop.notifier.host();
    let sent = || host.requests::<SignForProgram>().len();
    let before = sent();
    takes_off(&net, &laptop, &phone);
    let in_doubt = Submitted::InDoubt {
        frame: [7; 32],
        until: 9,
    };
    host.handle::<SignForProgram>(move |_| Ok(in_doubt.clone()));
    laptop.runs();
    net.signs_for(PROGRAM, &host);
    laptop.hears_blocks(7..=9);
    assert_eq!((sent(), newest(&net)), (before + 1, (1, false)));
    laptop.hears_blocks(10..=12);
    assert_eq!((sent(), newest(&net)), (before + 2, (2, true)));
}
