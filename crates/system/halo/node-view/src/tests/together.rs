//! The network's pane once enough of its computers could validate it: why, how many of them this node
//! reaches, and what to do before the first vote; or what has to be settled first.
use super::sections::{reached, traffic_page};
use super::voting::{Network, connected_to, sheet_of};
use super::*;
use crate::candidates::{Candidates, ENOUGH};
use crate::words;
use node_wire::traffic;
use validators_role::Seating;
use view::testing;

/// One computer validates, and `residents` have caught up, each held back by `refused` where it says why.
fn joined(residents: usize, refused: Option<&str>) -> Network {
    let seating = Seating {
        refused: refused.map(str::to_owned),
        caught_up: Some(4100),
        awaited: None,
    };
    Network {
        validators: vec![THIS],
        needed: 1,
        seating: Some(seating.clone()),
        others: vec![seating; residents - 1],
        ..Network::default()
    }
}

fn enough() -> Network {
    joined(ENOUGH as usize - 1, None)
}

fn held_back() -> Network {
    let why = "this workspace has no memory limit";
    joined(ENOUGH as usize - 1, Some(why))
}

/// The network's pane where this node reaches one of the residents.
fn pane_of(signer: &[u8], network: Network) -> TestAppContext {
    let residents = network.residents().into_iter();
    let peers = residents.map(|computer| match computer.key == OTHER {
        true => connected(),
        false => reached(&computer.key, 0, Vec::new()),
    });
    pane_beside(peers.collect(), signer, network)
}

fn connected() -> traffic::Peer {
    reached(&OTHER, 4100, vec![traffic::PeerPath::Direct])
}

fn pane_beside(peers: Vec<traffic::Peer>, signer: &[u8], network: Network) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    cx.host().handle::<Tells<tells::Traffic>>(move |ask| {
        let mut page = traffic_page(ask)?;
        page.peers.rows = peers.clone();
        Ok(page)
    });
    sheet_of(cx, signer, network).0
}

#[test]
fn enough_computers_are_said_with_how_many_this_node_reaches_and_what_comes_before_the_first_vote()
{
    let cx = pane_of(&THIS, enough());
    let title = say!(enough_computers_joined, enough = ENOUGH);
    assert_eq!(texts_of(&cx, "nodes-together-title"), [title]);
    let says = texts_of(&cx, "nodes-together");
    let warning = "This workspace has one server, so it stops whenever that computer is off.";
    assert!(
        says.iter().any(|line| line.starts_with(warning)),
        "{says:?}"
    );
    let connected = "Computers connected here, excluding servers: 1 of 5.";
    let stands = Candidates {
        validators: 1,
        caught_up: 5,
        refused: None,
    };
    for said in [
        words::why_enough(&stands),
        connected.to_owned(),
        say!(open_each_to_vote).to_owned(),
    ] {
        assert!(says.contains(&said), "{said}: {says:?}");
    }
}

#[test]
fn a_node_that_cannot_say_whom_it_reaches_leaves_that_out() {
    let cx = pane_beside(vec![connected()], &THIS, enough());
    assert!(cx.find("nodes-together-connected").is_none());
    assert!(cx.has_text(say!(open_each_to_vote)));
}

#[test]
fn what_keeps_every_computer_from_a_seat_is_said_in_their_place_and_leads_to_where_it_is_settled() {
    let mut cx = pane_of(&THIS, held_back());
    let why = "This workspace has no memory limit.";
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
    for (signer, network) in [(THIS, joined(2, None)), (RESIDENT, enough())] {
        let cx = pane_of(&signer, network);
        assert!(cx.find("nodes-network-pane").is_some());
        assert!(cx.find("nodes-together").is_none(), "{signer:?}");
    }
}

#[test]
fn the_suggestion_fits_a_phone_360_390_and_430_wide() {
    for network in [enough(), held_back()] {
        let mut cx = pane_of(&THIS, network);
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        cx.run_until_parked();
        click(&mut cx, "nodes-network");
        testing::sweep(&mut cx, |cx| {
            assert!(cx.find("nodes-together").is_some(), "{:?}", cx.texts());
        });
    }
}
