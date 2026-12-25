use std::collections::BTreeSet;

use crate::{Holdings, KINDS, PROGRAMS, scope, writers};
use ownership::{Party, Policy, Scope, ScopeDefault, Writers};
use view::accounts::Names;

fn people() -> Names {
    let person = |(number, name): (u64, &str)| identity_contract::Profile {
        number,
        name: name.into(),
        kind: identity_contract::Kind::User,
    };
    Names::from_roster([(7, "Maya"), (9, "Ada")].map(person))
}

#[test]
fn the_kinds_are_the_ones_the_programs_claim() {
    let claimed: [(&str, &[&str]); 6] = [
        (chat::PROGRAM, &chat::OWNED),
        (conversations::PROGRAM, &conversations::OWNED),
        (forge::PROGRAM, &forge::OWNED),
        (harness::PROGRAM, &harness::OWNED),
        (egress::PROGRAM, &egress::OWNED),
        (files::PROGRAM, &files::OWNED),
    ];
    let declared: BTreeSet<_> = (claimed.into_iter())
        .flat_map(|(program, kinds)| kinds.iter().map(move |kind| (program, *kind)))
        .collect();
    let listed: BTreeSet<_> = KINDS.iter().map(|kind| (kind.program, kind.name)).collect();
    assert_eq!(listed, declared);
    let mut programs: Vec<&str> = Vec::new();
    for kind in &KINDS {
        if !programs.contains(&kind.program) {
            programs.push(kind.program);
        }
    }
    assert_eq!(programs, PROGRAMS);
}

#[test]
fn a_policy_says_who_may_write_beside_its_owner() {
    let maya = Party::Account(7);
    let names = people();
    let to_maya = |write: Writers| writers(&write, &maya, Some(&maya), &names);
    assert_eq!(to_maya(Writers::Anyone), "Anyone");
    assert_eq!(to_maya(Writers::Owner), "Only you");
    let team = Writers::Listed(vec![Party::Account(9), Party::Program("board".into())]);
    assert_eq!(to_maya(team.clone()), "You, Ada and board");
    let stranger = Writers::Listed(vec![Party::Account(12)]);
    assert_eq!(to_maya(stranger), "You and account 12");
    assert_eq!(to_maya(Writers::Listed(vec![maya.clone()])), "Only you");
    let to_ada = writers(&team, &maya, Some(&Party::Account(9)), &names);
    assert_eq!(to_ada, "Maya, Ada and board");
    assert_eq!(writers(&Writers::Owner, &maya, None, &names), "Only Maya");
}

#[test]
fn a_scope_with_no_default_inherits_the_next_wider_one() {
    let policy = |id, name: &str| Policy {
        id,
        owner: Party::Account(7),
        name: name.into(),
        write: Writers::Owner,
        retired: false,
        switched_to: None,
    };
    let holdings = Holdings {
        owner: Party::Account(7),
        open: None,
        only_me: Some(1),
        policies: vec![policy(1, "Only me"), policy(2, "Team"), policy(3, "Close")],
        defaults: vec![
            ScopeDefault {
                scope: Scope::Program(chat::PROGRAM.into()),
                policy: 2,
            },
            ScopeDefault {
                scope: Scope::Program(conversations::PROGRAM.into()),
                policy: 2,
            },
            ScopeDefault {
                scope: Scope::Kind("chat.message".into()),
                policy: 3,
            },
        ],
        names: Names::empty(),
    };
    let message = Scope::Kind("chat.message".into());
    let channel = Scope::Kind("chat.channel".into());
    assert_eq!(holdings.default_of(&message), Some(3));
    assert_eq!(holdings.inherited(&message), Some(2));
    assert_eq!(holdings.default_of(&channel), None);
    assert_eq!(holdings.inherited(&channel), Some(2));
    assert_eq!(
        holdings.inherited(&Scope::Kind("forge.repo".into())),
        Some(1)
    );
    assert_eq!(scope(&message), "Chat messages");
    assert_eq!(
        scope(&Scope::Program("files".into())),
        "Everything in files"
    );
    assert_eq!(scope(&Scope::Global), "Everything");
}

#[test]
fn an_item_says_whose_it_is_and_whether_its_policy_admits_the_reader() {
    use crate::Standing;
    use crate::item::{BEFORE, about, facts};
    let maya = Party::Account(7);
    let ada = Party::Account(9);
    let names = people();
    let team = Policy {
        id: 3,
        owner: maya.clone(),
        name: "Team".into(),
        write: Writers::Listed(vec![ada.clone()]),
        retired: false,
        switched_to: None,
    };
    let standing = |owns| Standing {
        record: Some(ownership::Record {
            owner: maya.clone(),
            policy: 3,
            kind: Some("chat.channel".into()),
        }),
        policy: Some(team.clone()),
        names: names.clone(),
        owns,
        admits: Some(true),
    };
    assert_eq!(about(&standing(true), Some(&maya)), "You and Ada");
    assert_eq!(about(&standing(false), Some(&ada)), "Maya and Ada");
    assert_eq!(
        facts(&standing(true), Some(&maya)),
        ["Owner: You", "Policy: Team", "Can edit: You and Ada"]
    );
    assert_eq!(
        facts(&standing(false), Some(&ada)),
        ["Owner: Maya", "Policy: Team", "Can edit: Maya and Ada"]
    );
    let kitchen = Party::Group(4);
    let mut shared = standing(true);
    shared.names.learn_group(4, Some("Kitchen".into()));
    shared.record = shared.record.map(|record| ownership::Record {
        owner: kitchen,
        ..record
    });
    assert_eq!(
        facts(&shared, Some(&maya))[0],
        "Owner: Kitchen (group)",
        "a group owns it, whoever of its members reads that"
    );
    let before = Standing {
        record: None,
        policy: None,
        names: Names::empty(),
        owns: false,
        admits: None,
    };
    assert_eq!(about(&before, Some(&ada)), BEFORE);
    assert_eq!(facts(&before, Some(&ada)), [BEFORE]);
}

#[test]
fn the_narrower_of_two_lists_lets_write_only_whom_both_let() {
    use crate::link::narrower;
    let listed =
        |numbers: &[u64]| Writers::Listed(numbers.iter().copied().map(Party::Account).collect());
    let kitchen = Writers::Listed(vec![Party::Group(4), Party::Account(2)]);
    assert_eq!(narrower(Writers::Anyone, listed(&[2])), listed(&[2]));
    assert_eq!(narrower(listed(&[2]), Writers::Anyone), listed(&[2]));
    assert_eq!(narrower(kitchen.clone(), Writers::Anyone), kitchen);
    assert_eq!(narrower(Writers::Owner, listed(&[2])), Writers::Owner);
    assert_eq!(narrower(listed(&[2]), Writers::Owner), Writers::Owner);
    assert_eq!(narrower(listed(&[2, 3]), listed(&[3, 4])), listed(&[3]));
    assert_eq!(narrower(listed(&[2]), listed(&[4])), Writers::Owner);
}

#[test]
fn a_policy_page_names_its_editors_owner_first_and_links_each_to_members() {
    use crate::page::{editors, label, party_link, policy_link};
    use ownership::{Party, Policy, Writers};
    let chain = "testnet#0a1b2c3d";
    let policy = Policy {
        id: 150,
        name: "trusted".into(),
        owner: Party::Account(21),
        retired: false,
        switched_to: None,
        write: Writers::Listed(vec![
            Party::Account(140),
            Party::Account(21),
            Party::Group(4),
        ]),
    };
    assert_eq!(
        editors(&policy),
        Some(vec![
            Party::Account(21),
            Party::Account(140),
            Party::Group(4)
        ])
    );
    let anyone = Policy {
        write: Writers::Anyone,
        ..policy.clone()
    };
    assert_eq!(editors(&anyone), None);
    assert_eq!(
        party_link(chain, &Party::Group(4)).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/group/4")
    );
    assert_eq!(
        party_link(chain, &Party::Account(21)).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/21")
    );
    assert_eq!(party_link(chain, &Party::Vote), None);
    assert_eq!(
        policy_link(chain, 150).as_deref(),
        Some("duck://testnet-0a1b2c3d/identity/policy/150")
    );
    assert_eq!(label(b"channel/alerts\0\0"), "channel/alerts");
    assert_eq!(label(&[0, 0, 0, 1]), "00000001");
}

#[test]
fn a_cursor_over_several_policies_items_says_which_and_where() {
    use crate::page::{cursor, split};
    assert_eq!(split(&cursor(2, b"next")), (2, Some(b"next".to_vec())));
    assert_eq!(split(&cursor(1, &[])), (1, None));
}
