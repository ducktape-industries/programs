//! A new network is found by its link through every coordinator its founding named, its founder is told
//! so, and what its founder turned off stays off.

use super::*;

const TOLD: &str = "You and people you invite can open this network from anywhere by its network link. For that, its name and its computers\u{2019} public keys are kept at relay.example:9100, never their addresses.";
const ONE_IS_ON: &str = "You can turn that off in “About this network”.";

fn server(key: u8, at: &str) -> halo::Coordinator {
    halo::Coordinator {
        key: vec![key; 32],
        at: at.to_owned(),
    }
}

fn listing_one() -> Fake {
    Fake {
        coordinators: vec![server(7, "relay.example:9100")],
        ..Fake::default()
    }
}

fn link_votes(fake: &Fake) -> usize {
    let chain = fake.chain.borrow();
    let ops = chain.decided.iter().filter_map(|motion| match motion {
        valset::Motion::Role { role, op } if role == abi::role::HALO => {
            Some(decoded::<halo::Op>(op))
        }
        _ => None,
    });
    ops.filter(|op| matches!(op, halo::Op::OpenByLink { .. }))
        .count()
}

#[test]
fn a_network_that_lists_a_coordinator_opens_by_its_link_and_its_founder_is_told() {
    let fake = listing_one();
    run(&fake, new()).unwrap();
    assert_eq!(fake.chain.borrow().found_through, [vec![7; 32]]);
    let told = format!("{TOLD} {ONE_IS_ON}");
    assert_eq!(what_is_on(&fake), ["", told.as_str()]);
}

#[test]
fn what_else_is_on_is_told_beside_it() {
    let fake = listing_one();
    recommending(Some(RECOMMENDED), &fake, new()).unwrap();
    let told = format!(
        "Updates come from {} and install by themselves. {TOLD} You can turn both off in “About this network”.",
        RECOMMENDED.name
    );
    assert_eq!(what_is_on(&fake), ["", told.as_str()]);
}

#[test]
fn a_network_that_lists_none_or_runs_an_older_halo_is_found_nowhere_and_told_nothing() {
    let older = Fake {
        has_an_older_halo: true,
        ..listing_one()
    };
    for fake in [Fake::default(), older] {
        run(&fake, new()).unwrap();
        assert!(fake.chain.borrow().found_through.is_empty());
        assert_eq!(link_votes(&fake), 0);
        assert_eq!(what_is_on(&fake), [""]);
    }
}

#[test]
fn a_founding_that_goes_on_votes_no_second_time_and_tells_what_stands() {
    let mut fake = listing_one();
    fake.coordinators.push(server(8, "own.example:9100"));
    run(&fake, new()).unwrap();
    assert_eq!(
        fake.chain.borrow().found_through,
        [vec![7; 32], vec![8; 32]]
    );

    fake.coordinators.pop();
    fake.chain.borrow_mut().found_through.pop();
    fake.showings.borrow_mut().clear();
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(link_votes(&fake), 1);
    let told = format!("{TOLD} {ONE_IS_ON}");
    assert_eq!(what_is_on(&fake), ["", told.as_str()]);
}

#[test]
fn a_link_its_founder_turned_off_stays_off_whatever_the_network_lists_since() {
    let mut fake = listing_one();
    run(&fake, new()).unwrap();
    fake.chain.borrow_mut().found_through.clear();
    for listed in [7, 8] {
        fake.coordinators = vec![server(listed, "relay.example:9100")];
        fake.showings.borrow_mut().clear();
        run(&fake, resume(Action::Continue)).unwrap();
        assert_eq!(link_votes(&fake), 1);
        assert_eq!(what_is_on(&fake), [""]);
    }
}

const LINKS: PublicLinks = PublicLinks {
    page: "https://links.example.org",
    through: [7; 32],
};

pub(super) fn with_page() -> Fake {
    Fake {
        public_links: Some(LINKS),
        ..listing_one()
    }
}

#[test]
fn the_founder_sets_the_page_once_and_a_clear_sticks() {
    let mut fake = with_page();
    fake.coordinators.insert(0, server(8, "own.example:9100"));
    run(&fake, new()).unwrap();
    let entry = fake.chain.borrow_mut().link_page.take().unwrap();
    assert_eq!(entry.value, profile::Value::Text(LINKS.page.to_owned()));
    assert_eq!(entry.set_by, FOUNDER_ACCOUNT);
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(fake.chain.borrow().link_page.is_none());
    assert_eq!(ops(&fake, profile::PROGRAM).len(), 1);
}

#[test]
fn adding_ownership_after_the_network_started_does_not_pick_a_page() {
    let mut fake = Fake {
        running: Some(vec![profile::PROGRAM]),
        ..with_page()
    };
    run(&fake, new()).unwrap();
    assert!(fake.chain.borrow().owners.is_none());
    fake.running = Some(vec![ownership::PROGRAM, profile::PROGRAM]);
    run(&fake, resume(Action::Continue)).unwrap();
    assert!(fake.chain.borrow().owners.is_some());
    assert!(ops(&fake, profile::PROGRAM).is_empty());
}

#[test]
fn the_page_needs_a_recommendation_and_a_shared_coordinator_key() {
    let other = Fake {
        coordinators: vec![server(8, "relay.example:9100")],
        ..with_page()
    };
    let none = Fake {
        coordinators: Vec::new(),
        ..with_page()
    };
    let older = Fake {
        has_an_older_halo: true,
        ..with_page()
    };
    for mut fake in [listing_one(), other, none, older] {
        fake.declines = Some(profile::PROGRAM);
        run(&fake, new()).unwrap();
        assert!(ops(&fake, profile::PROGRAM).is_empty());
    }
}

#[test]
fn a_pack_without_the_profile_or_its_links_entry_still_founds() {
    let no_profile = Fake {
        running: Some(vec![ownership::PROGRAM]),
        ..with_page()
    };
    let older = Fake {
        has_an_older_profile: true,
        ..with_page()
    };
    for fake in [no_profile, older] {
        run(&fake, new()).unwrap();
        assert!(ops(&fake, profile::PROGRAM).is_empty());
    }
}

#[test]
fn neither_an_existing_page_nor_an_existing_owner_gets_the_packs_choice() {
    let custom = with_page();
    custom.chain.borrow_mut().link_page = Some(profile::Entry {
        value: profile::Value::Text("https://our.example.org".to_owned()),
        set_by: FOUNDER_ACCOUNT,
        height: HEIGHT,
    });
    let named = with_page();
    named.chain.borrow_mut().owners = Some(9);
    for fake in [custom, named] {
        run(&fake, new()).unwrap();
        assert!(ops(&fake, profile::PROGRAM).is_empty());
    }
}

#[test]
fn an_unanswered_profile_query_is_not_an_empty_profile() {
    let fake = Fake {
        declines: Some(profile::PROGRAM),
        ..with_page()
    };
    let why = run(&fake, new()).unwrap_err();
    assert!(why.contains("no such row"), "{why}");
    assert!(ops(&fake, profile::PROGRAM).is_empty());
}
