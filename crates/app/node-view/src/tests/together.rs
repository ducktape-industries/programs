//! The network's pane once enough of its computers could validate it: why, how many of them this node
//! reaches, and what to do before the first vote; or what has to be settled first.
use super::sections::{reached, traffic_page};
use super::voting::{Network, connected_to, sheet_of};
use super::*;
use crate::words;
use node_wire::traffic;
use valset::{Candidates, Seating};
use view::testing;

fn both() -> Candidates {
    Candidates {
        enough: 3,
        validators: 1,
        caught_up: 2,
        refused: None,
    }
}

fn connected() -> traffic::Peer {
    reached(&OTHER, 4100, vec![traffic::PeerPath::Direct])
}

fn pane_of(signer: &[u8], candidates: Candidates) -> TestAppContext {
    let away = reached(&RESIDENT, 0, Vec::new());
    pane_beside(vec![connected(), away], signer, candidates)
}

fn pane_beside(peers: Vec<traffic::Peer>, signer: &[u8], candidates: Candidates) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<Tells<tells::Traffic>>(move |ask| {
        let mut page = traffic_page(ask)?;
        page.peers.rows = peers.clone();
        Ok(page)
    });
    let network = Network {
        validators: vec![THIS],
        needed: 1,
        seating: Some(Seating {
            refused: candidates.refused.clone(),
            caught_up: Some(4100),
            awaited: None,
        }),
        candidates: Some(candidates),
        ..Network::default()
    };
    sheet_of(cx, signer, network).0
}

#[test]
fn enough_computers_are_said_with_how_many_this_node_reaches_and_what_comes_before_the_first_vote()
{
    let cx = pane_of(&THIS, both());
    let title = say!(enough_computers_joined, enough = 3u64);
    assert_eq!(texts_of(&cx, "nodes-together-title"), [title]);
    let says = texts_of(&cx, "nodes-together");
    let connected = "Connected to this node now: 1 of the 2 computers that aren't validators.";
    for said in [
        words::why_enough(&both()),
        connected.to_owned(),
        say!(open_each_to_vote).to_owned(),
    ] {
        assert!(says.contains(&said), "{said}: {says:?}");
    }
}

#[test]
fn a_node_that_cannot_say_whom_it_reaches_leaves_that_out() {
    let cx = pane_beside(vec![connected()], &THIS, both());
    assert!(cx.find("nodes-together-connected").is_none());
    assert!(cx.has_text(say!(open_each_to_vote)));
}

#[test]
fn what_keeps_every_computer_from_a_seat_is_said_in_their_place_and_leads_to_where_it_is_settled() {
    let refused = Some("no memory limit has been voted for this network".into());
    let mut cx = pane_of(&THIS, Candidates { refused, ..both() });
    let why = "No memory limit has been voted for this network.";
    assert_eq!(texts_of(&cx, "nodes-together-refused"), [why]);
    assert!(cx.find("nodes-together-connected").is_none());
    assert!(!cx.has_text(say!(open_each_to_vote)), "no vote is next");
    connected_to(&mut cx, "wasabi#725bcad1");
    click(&mut cx, "nodes-to-what-holds-it-back");
    let visits = cx.host().requests::<view::methods::LinkVisit>();
    let settings = "duck://wasabi-725bcad1/valset/settings";
    assert_eq!(visits.last().unwrap().link, settings);
}

#[test]
fn nothing_is_suggested_while_fewer_could_validate_nor_to_a_reader_who_does_not_vote() {
    let few = Candidates {
        enough: 6,
        ..both()
    };
    for (signer, candidates) in [(THIS, few), (RESIDENT, both())] {
        let cx = pane_of(&signer, candidates);
        assert!(cx.find("nodes-network-pane").is_some());
        assert!(cx.find("nodes-together").is_none(), "{signer:?}");
    }
}

#[test]
fn the_suggestion_fits_a_phone_360_390_and_430_wide() {
    let refused = Some("no memory limit has been voted for this network".into());
    for candidates in [both(), Candidates { refused, ..both() }] {
        let mut cx = pane_of(&THIS, candidates);
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        click(&mut cx, "nodes-network");
        testing::sweep(&mut cx, |cx| {
            assert!(cx.find("nodes-together").is_some(), "{:?}", cx.texts());
        });
    }
}
