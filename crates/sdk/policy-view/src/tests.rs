use std::collections::{BTreeMap, BTreeSet};

use crate::{Holdings, KINDS, PROGRAMS, scope, writers};
use ownership::{Party, Policy, Scope, ScopeDefault, Writers};

#[test]
fn the_kinds_are_the_ones_the_programs_claim() {
    let claimed = [
        (chat::PROGRAM, chat::tables::CHANNELS.kind()),
        (
            conversations::PROGRAM,
            conversations::tables::MESSAGE_IDS.kind(),
        ),
        (forge::PROGRAM, forge::tables::REVIEWS.kind()),
        (forge::PROGRAM, forge::tables::AUTHORSHIP.kind()),
        (forge::PROGRAM, forge::tables::CUSTODY.kind()),
        (forge::PROGRAM, forge::tables::SETTINGS_CUSTODY.kind()),
        (harness::PROGRAM, harness::tables::CONVERSATIONS.kind()),
        (egress::PROGRAM, egress::tables::SERVICES.kind()),
        (files::PROGRAM, files::tables::GUARDED.kind()),
        (files::PROGRAM, files::tables::PINS.kind()),
    ];
    let declared: BTreeSet<_> = claimed
        .into_iter()
        .map(|(program, kind)| (program, kind.expect("an owned table")))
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
    let names = BTreeMap::from([(7, "Maya".to_owned()), (9, "Ada".to_owned())]);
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
        names: BTreeMap::new(),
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
    use crate::item::{BEFORE, about, facts};
    use crate::{Editing, Item, Standing};
    let maya = Party::Account(7);
    let ada = Party::Account(9);
    let names = BTreeMap::from([(7, "Maya".to_owned()), (9, "Ada".to_owned())]);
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
    let before = Standing {
        record: None,
        policy: None,
        names: BTreeMap::new(),
        owns: false,
        admits: None,
    };
    assert_eq!(about(&before, Some(&ada)), BEFORE);
    assert_eq!(facts(&before, Some(&ada)), [BEFORE]);
    let item = Item {
        program: "chat".into(),
        key: vec![1],
        label: "#general".into(),
    };
    let editing: Editing<()> = Editing {
        item: Some(item.clone()),
        standing: view::Loadable::Ready(standing(false)),
        ..Editing::default()
    };
    assert_eq!(editing.admits(&item), Some(true));
    let other = Item {
        key: vec![2],
        ..item.clone()
    };
    assert_eq!(editing.admits(&other), None, "another item is not read");
}

#[test]
fn the_narrower_of_two_lists_lets_write_only_whom_both_let() {
    use crate::link::narrower;
    use ::program::{Ownership as List, Party as Listed};
    let listed =
        |numbers: &[u64]| List::Listed(numbers.iter().copied().map(Listed::Account).collect());
    assert_eq!(narrower(List::Anyone, listed(&[2])), listed(&[2]));
    assert_eq!(narrower(listed(&[2]), List::Anyone), listed(&[2]));
    assert_eq!(narrower(List::Owner, listed(&[2])), List::Owner);
    assert_eq!(narrower(listed(&[2]), List::Owner), List::Owner);
    assert_eq!(narrower(listed(&[2, 3]), listed(&[3, 4])), listed(&[3]));
    assert_eq!(narrower(listed(&[2]), listed(&[4])), List::Owner);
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
fn a_policy_governs_the_items_of_every_policy_switched_into_it_and_its_items_page_on() {
    use crate::page::{cursor, split, switched_into};
    use ownership::{Party, Policy, Writers};
    let policy = |id: u64, switched_to: Option<u64>| Policy {
        id,
        name: format!("#{id}"),
        owner: Party::Account(21),
        retired: switched_to.is_some(),
        switched_to,
        write: Writers::Owner,
    };
    let owned = [
        policy(30, None),
        policy(31, Some(30)),
        policy(32, Some(31)),
        policy(33, Some(40)),
        policy(40, None),
    ];
    assert_eq!(switched_into(30, &owned), [30, 31, 32]);
    assert_eq!(switched_into(40, &owned), [40, 33]);
    assert_eq!(split(&cursor(2, b"next")), (2, Some(b"next".to_vec())));
    assert_eq!(split(&cursor(1, &[])), (1, None));
}
