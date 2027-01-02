mod row;

use view::sentence::Speech;

use crate::{Label, Screens, Standing, policy_name, writers};
use identity_role::{Kind, Known, Profile};
use ownership_role::{Letting, ONLY_ME, Owned, Party, Policy, Writers};
use view::accounts::Names;

fn people() -> Names {
    let person = |(number, name): (u64, &str)| {
        Known::from(Profile {
            number,
            name: name.into(),
            kind: Kind::User,
        })
    };
    Names::of([(7, "Maya"), (9, "Ada")].map(person))
}

fn accounts(numbers: &[u64]) -> Vec<Party> {
    numbers.iter().copied().map(Party::Account).collect()
}

#[test]
fn a_policy_is_kept_under_one_name_whichever_language_its_maker_reads() {
    let label = Label::Words(crate::sentences::owner);
    let (said, kept) = Speech::brought("ko").saying(|| (label.said().to_owned(), label.kept()));
    assert_eq!((said.as_str(), kept.as_str()), ("소유자", "Owner"));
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

fn owned(owner: Party, write: Writers) -> Owned {
    Owned {
        policy_owner: owner.clone(),
        owner,
        policy: 3,
        name: "Team".into(),
        write,
        retired: false,
        revision: 1,
        lets: Vec::new(),
    }
}

#[test]
fn an_item_says_who_may_write_it_to_whoever_reads() {
    use crate::item::{BEFORE, about};
    let (maya, ada) = (Party::Account(7), Party::Account(9));
    let standing = |owned: Option<Owned>| Standing {
        owned,
        names: people(),
        owns: false,
        admits: None,
        screens: Screens::default(),
    };
    let team = standing(Some(owned(maya.clone(), Writers::Listed(accounts(&[9])))));
    assert_eq!(about(&team, Some(&maya)), "You and Ada");
    assert_eq!(about(&team, Some(&ada)), "Maya and Ada");
    assert_eq!(about(&standing(None), Some(&ada)), BEFORE.said());
}

#[test]
fn the_policy_that_lets_its_owner_alone_is_called_me_to_them_alone() {
    let only_me = Policy {
        id: 1,
        owner: Party::Account(7),
        name: ONLY_ME.into(),
        write: Writers::Owner,
        retired: false,
        switched_to: None,
    };
    assert_eq!(policy_name(&only_me, Some(&Party::Account(7))), "Only me");
    let to_ada = policy_name(&only_me, Some(&Party::Account(9)));
    assert_eq!(to_ada, "Only its owner");
}

#[test]
fn a_changed_list_says_who_comes_and_who_goes() {
    let changed = crate::link::between(&accounts(&[2, 3]), &accounts(&[3, 4]));
    let (add, remove) = (accounts(&[4]), accounts(&[2]));
    assert_eq!(changed, Letting::Amended { add, remove });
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
fn a_policy_names_its_editors_owner_first_and_links_each_to_the_screen_that_shows_them() {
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
    let editors = [Party::Account(21), Party::Account(140), Party::Group(4)];
    assert_eq!(crate::facts::editors(&policy), Some(editors.into()));
    let anyone = Policy {
        write: Writers::Anyone,
        ..policy.clone()
    };
    assert_eq!(crate::facts::editors(&anyone), None);
    let screens = Screens {
        people: Some("acme/people".into()),
        sharing: Some("acme/teams".into()),
    };
    let link = |party: Party| screens.party(chain, &party);
    let there = "duck://testnet-0a1b2c3d/@acme";
    assert_eq!(
        link(Party::Group(4)),
        Some(format!("{there}/teams/group/4"))
    );
    assert_eq!(link(Party::Account(21)), Some(format!("{there}/people/21")));
    assert_eq!(link(Party::Vote), None);
    let page = screens.policy(chain, 150);
    assert_eq!(page, Some(format!("{there}/teams/policy/150")));
    assert_eq!(Screens::default().policy(chain, 150), None);
}
