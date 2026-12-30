//! The account of a resource: one for good, given to the program that keeps the resource, which that
//! program alone acts as.

use super::*;
use crate::{Being, Nature, ResourceAddress, Sort};

const COLLECTIVES: &str = "tidepool/collectives";
const LIBRARY: &str = "tidepool/library";
const LAB: &str = "Tidepool Lab";

fn resource(kind: &str, id: &str, name: &str) -> Op {
    Op::ResourceAccount {
        kind: kind.into(),
        id: id.into(),
        name: name.into(),
    }
}

fn asked_by(store: &MockHost, program: &str, op: Op) -> u64 {
    run(store, &from_program(store, program), op).unwrap()
}

fn lab(store: &MockHost) -> (u64, u64) {
    let keeper = account_of(store, COLLECTIVES);
    let lab = asked_by(store, COLLECTIVES, resource("collective", "7", LAB));
    (keeper, lab)
}

fn of_resource(store: &MockHost, program: &str, kind: &str, id: &str) -> Option<u64> {
    let asked = Query::OfResource {
        program: program.into(),
        kind: kind.into(),
        id: id.into(),
    };
    match query(store, asked) {
        Reply::Number(number) => number,
        other => panic!("{other:?}"),
    }
}

fn bound_to(store: &MockHost, account: u64) -> Option<ResourceAddress> {
    match query(store, Query::BoundTo { account }) {
        Reply::BoundTo(resource) => resource.map(|resource| resource.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn collective(program: &str, id: &str) -> ResourceAddress {
    ResourceAddress {
        program: program.into(),
        kind: "collective".into(),
        id: id.into(),
    }
}

#[test]
fn a_resource_gets_one_account_which_is_read_from_the_resource_and_back() {
    let store = memory();
    assert_eq!(of_resource(&store, COLLECTIVES, "collective", "7"), None);
    let (keeper, lab) = lab(&store);
    let account = get(&store, lab);
    assert_eq!(account.card.name, LAB);
    let kept = Control::Program {
        manager: keeper,
        category: Category::Resource,
        life: Life::Active { keys: Vec::new() },
        script: None,
    };
    assert_eq!(account.control, kept);
    let again = asked_by(&store, COLLECTIVES, resource("collective", "7", LAB));
    assert_eq!(again, lab);
    assert_eq!(
        of_resource(&store, COLLECTIVES, "collective", "7"),
        Some(lab)
    );
    assert_eq!(bound_to(&store, lab), Some(collective(COLLECTIVES, "7")));
    assert_eq!(of_resource(&store, COLLECTIVES, "collective", "8"), None);
    assert_eq!(bound_to(&store, keeper), None);
    let alice = create(&store, ALICE, "Alice");
    assert_eq!(alice, lab + 1, "asking again takes no number");
    let scout = create_agent(&store, ALICE, "Scout");
    assert_eq!(bound_to(&store, scout), None);
}

#[test]
fn resources_that_differ_in_program_kind_or_id_have_accounts_of_their_own() {
    let store = memory();
    account_of(&store, COLLECTIVES);
    account_of(&store, LIBRARY);
    let resources = [
        (COLLECTIVES, "collective", "7"),
        (LIBRARY, "collective", "7"),
        (COLLECTIVES, "council", "7"),
        (COLLECTIVES, "collective", "7/8"),
        (COLLECTIVES, "collective/7", "8"),
        (COLLECTIVES, "collective7", ""),
    ];
    let accounts = resources.map(|(program, kind, id)| {
        let account = asked_by(&store, program, resource(kind, id, LAB));
        assert_eq!(of_resource(&store, program, kind, id), Some(account));
        account
    });
    let distinct = std::collections::BTreeSet::from(accounts);
    assert_eq!(distinct.len(), resources.len());
}

#[test]
fn only_a_program_acting_as_itself_asks_for_a_resources_account() {
    let store = memory();
    let (keeper, lab) = lab(&store);
    let library = account_of(&store, LIBRARY);
    create(&store, ALICE, "Alice");
    let sent_as = |program: &str, account: Option<u64>| {
        let origin = Origin::Program(program.into());
        env(origin, account.map(Principal::Account), 100)
    };
    let strangers = [
        signed(&store, ALICE),
        root(),
        sent_as(COLLECTIVES, None),
        sent_as(COLLECTIVES, Some(lab)),
        sent_as(COLLECTIVES, Some(library)),
        sent_as(LIBRARY, Some(keeper)),
        sent_as("tidepool/unknown", Some(keeper)),
    ];
    for stranger in strangers {
        let refused = refused(&store, &stranger, resource("collective", "8", LAB));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{stranger:?}");
    }
    assert_eq!(of_resource(&store, COLLECTIVES, "collective", "8"), None);
}

#[test]
fn the_program_that_keeps_the_resource_alone_runs_its_account_and_only_while_it_acts() {
    let store = memory();
    let (_, lab) = lab(&store);
    account_of(&store, LIBRARY);
    let keeper = from_program(&store, COLLECTIVES);
    assert_eq!(runs(&store, COLLECTIVES, lab).unwrap(), Some(lab));
    for stranger in [LIBRARY, "tidepool/unknown"] {
        let refused = runs(&store, stranger, lab).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    run(&store, &keeper, Op::Suspend { account: lab }).unwrap();
    let paused = runs(&store, COLLECTIVES, lab).unwrap_err();
    assert_eq!(paused.code, code::UNAUTHORIZED);
    let asked = asked_by(&store, COLLECTIVES, resource("collective", "7", LAB));
    assert_eq!(asked, lab, "asking does not let it act again");
    assert!(runs(&store, COLLECTIVES, lab).is_err());
    run(&store, &keeper, Op::Resume { account: lab }).unwrap();
    assert_eq!(runs(&store, COLLECTIVES, lab).unwrap(), Some(lab));
}

#[test]
fn a_program_that_manages_an_agent_does_not_run_it_without_a_script() {
    let store = memory();
    account_of(&store, COLLECTIVES);
    let agent = Op::CreateAgent {
        name: "Scout".into(),
    };
    let scout = asked_by(&store, COLLECTIVES, agent);
    let refused = runs(&store, COLLECTIVES, scout).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn nothing_else_is_ever_given_a_resources_account_to_act_as() {
    let store = memory();
    let (_, lab) = lab(&store);
    let alice = create(&store, ALICE, "Alice");
    account_of(&store, LIBRARY);
    let itself = env(
        Origin::Program(COLLECTIVES.into()),
        Some(Principal::Account(lab)),
        100,
    );
    let senders = [
        from_program(&store, COLLECTIVES),
        itself,
        signed(&store, ALICE),
        root(),
    ];
    for sender in &senders {
        for another in [
            agent_key(lab, BOT, 0),
            Op::SetManager {
                account: lab,
                manager: alice,
            },
        ] {
            assert_eq!(refused(&store, sender, another).code, code::WRONG_STATE);
        }
    }
    for sender in &senders[..2] {
        let refused = refused(&store, sender, run_by(lab, Some(LIBRARY)));
        assert_eq!(refused.code, code::WRONG_STATE);
    }
    let stranger = refused(&store, &signed(&store, ALICE), Op::Revoke { account: lab });
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    assert_eq!(signed(&store, BOT).sender, None);
    assert_eq!(runs(&store, COLLECTIVES, lab).unwrap(), Some(lab));
}

#[test]
fn a_resource_whose_account_was_revoked_never_gets_another() {
    let store = memory();
    let (_, lab) = lab(&store);
    let keeper = from_program(&store, COLLECTIVES);
    run(&store, &keeper, Op::Revoke { account: lab }).unwrap();
    assert!(runs(&store, COLLECTIVES, lab).is_err());
    let refused = refused(&store, &keeper, resource("collective", "7", "Another Lab"));
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(
        of_resource(&store, COLLECTIVES, "collective", "7"),
        Some(lab)
    );
    assert_eq!(bound_to(&store, lab), Some(collective(COLLECTIVES, "7")));
    let next = asked_by(&store, COLLECTIVES, resource("collective", "8", LAB));
    assert_eq!(runs(&store, COLLECTIVES, next).unwrap(), Some(next));
}

#[test]
fn a_renamed_program_keeps_the_accounts_of_its_resources() {
    let store = memory();
    let (_, lab) = lab(&store);
    let renamed = "reef/collectives";
    let ask = abi::kernel::identity::Ask::RenameProgram {
        from: COLLECTIVES.into(),
        to: renamed.into(),
    };
    kernel(&store, ask).unwrap();
    let again = asked_by(&store, renamed, resource("collective", "7", LAB));
    assert_eq!(again, lab);
    assert_eq!(runs(&store, renamed, lab).unwrap(), Some(lab));
    assert!(runs(&store, COLLECTIVES, lab).is_err());
    assert_eq!(bound_to(&store, lab), Some(collective(renamed, "7")));
    assert_eq!(of_resource(&store, renamed, "collective", "7"), Some(lab));
    assert_eq!(of_resource(&store, COLLECTIVES, "collective", "7"), None);
}

#[test]
fn the_account_shows_the_name_its_program_last_asked_under() {
    let store = memory();
    let (_, lab) = lab(&store);
    let named = |name: &str| {
        asked_by(&store, COLLECTIVES, resource("collective", "7", name));
        get(&store, lab).card.name
    };
    assert_eq!(named("Reef Lab"), "Reef Lab");
    assert_eq!(named(" Reef Lab "), "Reef Lab");
    let keeper = from_program(&store, COLLECTIVES);
    for id in ["7", "8"] {
        let nameless = refused(&store, &keeper, resource("collective", id, " "));
        assert_eq!(nameless.code, code::INVALID_INPUT);
    }
    assert_eq!(get(&store, lab).card.name, "Reef Lab");
}

#[test]
fn a_resources_account_is_told_as_neither_a_person_nor_an_agent() {
    let store = memory();
    let (keeper, lab) = lab(&store);
    let nature = |number| match query(&store, Query::Crossing { number }) {
        Reply::Crossing(Some(card)) => card.read().unwrap().nature.read(),
        other => panic!("{other:?}"),
    };
    let standing = |standing| Some(Nature::Resource { standing });
    assert_eq!(nature(lab), standing(Standing::Active));
    let suspend = Op::Suspend { account: lab };
    run(&store, &from_program(&store, COLLECTIVES), suspend).unwrap();
    assert_eq!(nature(lab), standing(Standing::Suspended));
    assert_eq!(
        query(&store, Query::Being { number: lab }),
        Reply::Being(Some(Being::Program))
    );
    let account = get(&store, lab);
    assert_eq!(account.nature(), standing(Standing::Suspended));
    assert_eq!(
        account.kind(),
        Kind::Program {
            manager: keeper,
            category: Category::Resource,
            standing: Standing::Suspended,
            script: None,
        }
    );
}

fn found(store: &MockHost, asked: Query) -> Vec<u64> {
    match query(store, asked) {
        Reply::Found(page) => (page.items.iter())
            .map(|face| face.read().unwrap().number)
            .collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_resources_account_is_found_with_the_programs_accounts_and_not_where_one_is_spoken_to() {
    let founded = memory();
    Identity::init(&founded.exec(root()), &[]).unwrap();
    for store in [founded, memory()] {
        let (keeper, lab) = lab(&store);
        let named = |starts: &str, programs| {
            let asked = Query::Named {
                starts: starts.into(),
                programs,
                page: PageRequest::first(20),
            };
            found(&store, asked)
        };
        let among = |sort| {
            let page = PageRequest::first(20);
            found(&store, Query::Among { sort, page })
        };
        let scripted = Query::RunBy {
            program: COLLECTIVES.into(),
            page: PageRequest::first(20),
        };
        let nobody = Vec::<u64>::new();
        assert_eq!(named("lab", true), [lab]);
        assert_eq!(named("lab", false), nobody);
        assert_eq!(among(Sort::Program), [keeper, lab]);
        assert_eq!(among(Sort::Agent), nobody);
        assert_eq!(found(&store, scripted), nobody);
        let renamed = resource("collective", "7", "Reef Press");
        asked_by(&store, COLLECTIVES, renamed);
        assert_eq!(named("lab", true), nobody);
        assert_eq!(named("press", true), [lab]);
        let gone = Op::Revoke { account: lab };
        run(&store, &from_program(&store, COLLECTIVES), gone).unwrap();
        assert_eq!(named("press", true), nobody);
        assert_eq!(among(Sort::Program), [keeper]);
    }
}
