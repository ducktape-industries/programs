//! The network's short link: the vote that turns it on and off, what whoever agrees to it reads, and
//! what stands in its way.
use valset::{Motion, QueryPolicy};
use view::testing::TestAppContext;

use super::host::*;

const TURN: &str = "network-link-turn";
const KEPT: &str = "While it is on, relay.example:9100 keeps this network’s name, a fingerprint of its first block, and the public keys of the computers that run it, with each change of them. It keeps none of their addresses.";
const LOOKED_UP: &str = "Anyone who has the link can look this up there.";
const UNTIL: &str = "It is deleted when the validators vote it off, or once none of those computers has been connected there for 90 days.";
const ADDRESS: &str = "While it is on, whoever opens a public link to a page or a file here can see the internet address of the computer this network runs on. That includes links made before.";

fn turned(through: Vec<Vec<u8>>) -> Motion {
    let op = halo::Op::OpenByLink { through };
    part(abi::role::HALO, abi::encode(&op)).motion()
}

fn shows(link: Link) -> (TestAppContext, Held) {
    shows_on(Net::alone(), link)
}

fn shows_on(net: Net, link: Link) -> (TestAppContext, Held) {
    let (mut cx, held) = settings_on_chain(Net {
        link: Some(link),
        ..net
    });
    press(&mut cx, "short-link");
    (cx, held)
}

#[test]
fn the_short_link_is_turned_on_and_off_again_by_a_vote_each() {
    let closed = Net {
        reading: QueryPolicy::Closed,
        ..Net::alone()
    };
    let (mut cx, held) = shows_on(closed, Link::off());
    let only_here =
        "duck://wasabi-725bcad1 opens this network only on a device that has been here before.";
    let told = [KEPT, LOOKED_UP, UNTIL, ADDRESS];
    reads(&cx, &[only_here, "Start a vote to turn it on"]);
    reads(&cx, &told);
    press(&mut cx, TURN);
    let on = turned(vec![server_key(0)]);
    assert_eq!(sent(&cx), [ask(on.clone())]);
    reads(&cx, &["Short link: On", "0 of 1 agreed"]);
    has_none(&cx, &[TURN]);
    approve(&mut cx, &held, &on, &[0]);
    let anywhere = "duck://wasabi-725bcad1 opens this network from anywhere. Members get in at once, a new phone is added from another device, and newcomers need an invite.";
    reads(&cx, &[anywhere, "Start a vote to turn it off"]);
    reads(&cx, &told);
    press(&mut cx, TURN);
    let off = turned(Vec::new());
    assert_eq!(sent(&cx)[1..], [ask(off.clone())]);
    approve(&mut cx, &held, &off, &[0]);
    reads(&cx, &[only_here]);
}

#[test]
fn where_anyone_may_make_an_account_the_link_asks_newcomers_for_no_invite() {
    let (cx, _) = shows(Link::on());
    let anyone = "duck://wasabi-725bcad1 opens this network from anywhere. Members get in at once, a new phone is added from another device, and anyone new can make an account.";
    reads(&cx, &[anyone]);
}

#[test]
fn whoever_is_asked_to_agree_reads_what_is_kept_until_when_and_who_sees_the_address() {
    let on = turned(vec![server_key(0)]);
    let (cx, _) = on_chain(Net {
        link: Some(Link::off()),
        waiting: vec![waits(&on, vec![node_key(1)])],
        asked: vec![request(&on, 2, &[READER, 3, 4, 5])],
        ..Net::default()
    });
    let told = [KEPT, LOOKED_UP, UNTIL, ADDRESS].join(" ");
    reads(&cx, &["Short link: On", &told]);
}

#[test]
fn a_link_no_server_has_taken_yet_says_what_it_waits_for() {
    let (cx, _) = shows(Link {
        is_taken: false,
        ..Link::on()
    });
    let waits = "It is on, but no server has this network yet. That takes a server below that finds networks by their links, and validators with the newest Core and Halo. If it has both and still does not work, the command ducktape link on a validator says what is missing.";
    let needs = [
        "Not working yet",
        waits,
        "Open Software",
        "Start a vote to turn it off",
    ];
    reads(&cx, &needs);
}

#[test]
fn a_network_that_names_no_server_is_led_to_where_one_is_named() {
    let (cx, _) = shows(Link {
        servers: &[],
        ..Link::off()
    });
    reads(&cx, &["Needs a server", "Open Invites"]);
    has_none(&cx, &[TURN, "network-head-told"]);
}
