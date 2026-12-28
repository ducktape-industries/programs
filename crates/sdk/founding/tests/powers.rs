//! What each program's code asks to do on a computer, held to powers.toml, so that no power comes with a
//! change that does not say so.
use std::collections::{BTreeMap, BTreeSet};

use abi::role::halo::Capability;

const LISTED: &str = include_str!("../powers.toml");

const SPEAK_TO_THE_NETWORK: [Capability; 2] = [Capability::Submit, Capability::Lane];

type Powers = BTreeMap<String, BTreeSet<String>>;

fn every() -> impl Iterator<Item = &'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied())
}

fn asked() -> Powers {
    let stated = every().filter_map(|program| {
        let on_a_computer = founding::requires(program)?.halo?;
        let grants = on_a_computer.grants.into_iter();
        let grants = grants.chain(on_a_computer.optional);
        let over_a_computer = grants.filter(|grant| !SPEAK_TO_THE_NETWORK.contains(grant));
        let named = over_a_computer.map(|grant| grant.as_str().to_owned());
        let powers: BTreeSet<String> = named.collect();
        Some((founding::name(program)?.to_owned(), powers))
    });
    stated.filter(|(_, powers)| !powers.is_empty()).collect()
}

#[test]
fn a_program_asks_for_no_power_over_a_computer_that_is_not_listed() {
    let listed: Powers = toml::from_str(LISTED).unwrap();
    assert_eq!(
        asked(),
        listed,
        "powers.toml lists other powers than the code asks for: a program gains one there only once a \
         person has said yes to that program and that power, both by name"
    );
}
