//! What each program's code asks to do on a computer and in its name, held to powers.toml, so that none of it
//! comes with a change that does not say so.
use std::collections::{BTreeMap, BTreeSet};

const LISTED: &str = include_str!("../powers.toml");

/// By program, what it asks for by its kind: `powers`, and `targets`.
type Asks = BTreeMap<String, BTreeMap<String, BTreeSet<String>>>;

fn every() -> impl Iterator<Item = &'static str> {
    founding::PROGRAMS
        .iter()
        .map(|(program, _)| *program)
        .chain(founding::UNVIEWED.iter().copied())
        .chain(founding::UNFOUNDED.iter().copied())
}

fn asked() -> Asks {
    let stated = every().filter_map(|program| {
        let on_a_computer = founding::requires(program)?.halo?;
        let powers = on_a_computer.grants.iter().chain(&on_a_computer.optional);
        let powers = powers.map(|power| power.as_str().to_owned()).collect();
        let targets = on_a_computer.targets.into_iter().collect();
        let mut asks = BTreeMap::from([("powers", powers), ("targets", targets)].map(kind));
        asks.retain(|_, each| !each.is_empty());
        Some((founding::name(program)?.to_owned(), asks))
    });
    stated.filter(|(_, asks)| !asks.is_empty()).collect()
}

fn kind((name, each): (&str, BTreeSet<String>)) -> (String, BTreeSet<String>) {
    (name.to_owned(), each)
}

#[test]
fn a_program_asks_for_nothing_on_a_computer_or_in_its_name_that_is_not_listed() {
    let listed: Asks = toml::from_str(LISTED).unwrap();
    assert_eq!(
        asked(),
        listed,
        "powers.toml lists something else than the code asks for: a program gains a power or a target there \
         only once a person has said yes to that program and that power or target, both by name"
    );
}

#[test]
fn local_models_are_named_before_unused_permissions_are_removed_but_not_given_at_install() {
    let model = founding::name("model").unwrap();
    let stated = founding::requires("model").unwrap().halo.unwrap();
    let local = halo::Capability::Loopback;
    assert!(stated.optional.contains(&local));
    assert!(!stated.grants.contains(&local));
    let after = founding::requires("halo").unwrap().lands_after;
    assert!(after.iter().any(|name| name == model));
    let Some(halo_role::Op::Permit { optional, .. }) = halo_role::lacking(model, stated, None)
    else {
        panic!("expected a vote for model's ordinary powers");
    };
    assert_eq!(
        optional,
        [
            halo::Capability::Http,
            halo::Capability::Secrets,
            halo::Capability::Upload,
        ]
    );
}
