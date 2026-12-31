//! The list of roads, held to what the code has: every name a page, a program or its code on a computer
//! can ask by, all that a page draws with, and every op of identity's.
use std::collections::BTreeSet;

use view_wire::NodeKind;
use view_wire::methods::{self, Capability, former};

use crate::{Of, road, roads, to_identity_between_strangers};

const GONE: &str = "-";

fn holds(of: Of, in_the_code: impl IntoIterator<Item = impl Into<String>>) {
    let has: BTreeSet<String> = in_the_code.into_iter().map(Into::into).collect();
    let listed: BTreeSet<String> = roads(of)
        .map(|road| road.name_in_the_code().to_owned())
        .collect();
    let unlisted: Vec<_> = has.difference(&listed).collect();
    let gone: Vec<_> = listed.difference(&has).collect();
    assert!(
        unlisted.is_empty() && gone.is_empty(),
        "roads.toml says of {of:?} what the code does not. A road out of a program that is not on the list, \
         closed or known to be open: {unlisted:?}. No longer in the code: {gone:?}. README.md says how to list one"
    );
}

fn of_an_op(names: Vec<String>) -> impl Iterator<Item = String> {
    names.into_iter().filter(|name| name != GONE)
}

fn asked_by_a_name_of_its_own(capability: &Capability) -> bool {
    let begins = format!("{}.", capability.as_str());
    let mut names = methods::ALL.iter().chain(former::ALL);
    names.any(|name| name.starts_with(&begins))
}

#[test]
fn whatever_a_page_can_ask_the_app_is_on_the_list() {
    let asked = methods::ALL.iter().chain(former::ALL).copied();
    let stated = Capability::ALL.into_iter();
    let stated = stated.filter(|capability| !asked_by_a_name_of_its_own(capability));
    holds(Of::Page, asked.chain(stated.map(Capability::as_str)));
}

#[test]
fn whatever_a_page_can_draw_with_is_on_the_list() {
    let kinds = NodeKind::ALL.iter().copied();
    holds(Of::Drawn, kinds.map(<&str>::from));
}

#[test]
fn whatever_a_page_can_have_the_person_sign_to_identity_is_on_the_list() {
    holds(
        Of::Identity,
        of_an_op(describe::variants::<identity_contract::Op>()),
    );
}

#[test]
fn whatever_a_program_can_ask_its_network_is_on_the_list() {
    holds(Of::Chain, of_an_op(describe::variants::<abi::HostOp>()));
}

#[test]
fn whatever_code_can_do_on_a_computer_is_on_the_list() {
    let powers = halo_role::Capability::ALL.into_iter();
    holds(Of::Computer, powers.map(|power| power.as_str()));
}

#[test]
fn whatever_code_can_ask_its_computer_is_on_the_list() {
    let asks = abi::asks::ASKS.iter().map(|line| match line.variant {
        Some((_, variant)) => format!("{}.{variant}", line.ask),
        None => line.ask.to_owned(),
    });
    holds(Of::Ask, asks);
}

#[test]
fn a_road_stands_on_the_list_once() {
    let every = [
        Of::Page,
        Of::Drawn,
        Of::Identity,
        Of::Chain,
        Of::Computer,
        Of::Ask,
        Of::Around,
    ];
    for of in every {
        let mut seen = BTreeSet::new();
        for road in roads(of) {
            assert!(seen.insert(&road.name), "{} is on it twice", road.name);
        }
    }
}

#[test]
fn an_op_the_person_is_said_to_be_asked_of_and_each_part_of_one_is_tried() {
    let attempts = to_identity_between_strangers();
    let tried: BTreeSet<&str> = attempts
        .iter()
        .map(|attempt| road(Of::Identity, attempt.road).name.as_str())
        .collect();
    let claims = roads(Of::Identity).filter(|road| road.asked || road.op_and_part().is_some());
    let untried: Vec<&str> = claims
        .map(|road| road.name.as_str())
        .filter(|name| !tried.contains(name))
        .collect();
    assert!(
        untried.is_empty(),
        "src/identity.rs tries none of these: {untried:?}"
    );
}
