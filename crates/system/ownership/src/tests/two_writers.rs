//! Two who change one policy, one item or one group from what each of them read: what both changed
//! stands, a change already made writes nothing, and one that can reach nothing says why.

use super::*;

const CY: Party = Party::Account(3);

fn chain_of_three() -> MockChain {
    let chain = chain();
    chain.hold(b"cy".to_vec(), 3);
    chain
}

fn policy(chain: &MockChain, id: PolicyId) -> Policy {
    let Reply::Policy(Some(policy)) = ask(chain, Query::Policy { id }) else {
        panic!("Policy answers the policy made")
    };
    policy
}

fn revision(chain: &MockChain, policy: PolicyId) -> Option<u64> {
    let Reply::Revision(revision) = ask(chain, Query::Revision { policy }) else {
        panic!("Revision answers a revision")
    };
    revision
}

fn done(chain: &MockChain, op: &Op) {
    act(chain, "ada", op).unwrap_or_else(|error| panic!("{op:?}: {error}"));
}

fn refused(chain: &MockChain, op: &Op, says: &str) {
    let error = act(chain, "ada", op).unwrap_err();
    assert_eq!(error.code, code::WRONG_STATE, "{op:?}");
    assert!(error.message.contains(says), "{op:?}: {}", error.message);
}

fn amend(policy: PolicyId, name: Option<&str>, add: Vec<Party>, remove: Vec<Party>) -> Op {
    Op::Amend {
        policy,
        name: name.map(str::to_owned),
        add,
        remove,
    }
}

fn regrant(policy: PolicyId, name: Option<&str>, to: Reach, add: Vec<Party>) -> Op {
    Op::Regrant {
        policy,
        name: name.map(str::to_owned),
        to,
        add,
        remove: Vec::new(),
    }
}

fn amend_item(key: &str, add: Vec<Party>, remove: Vec<Party>, like: Option<PolicyId>) -> Op {
    Op::AmendItem {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
        name: key.into(),
        add,
        remove,
        like,
    }
}

fn relink(key: &str, policy: PolicyId) -> Op {
    Op::Relink {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
        policy,
    }
}

fn hand(key: &str, to: Party) -> Op {
    Op::Transfer {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
        to,
    }
}

#[test]
fn who_may_write_picked_anew_leaves_the_name_another_gave_and_the_other_way_round() {
    let picks = [
        (Reach::Anyone, vec![], Writers::Anyone),
        (Reach::Owner, vec![], Writers::Owner),
        (Reach::Listed, vec![BOB], Writers::Listed(vec![BOB])),
    ];
    for (to, add, write) in picks {
        for named_first in [true, false] {
            let chain = chain();
            let team = made(&chain, "ada", "Team", Writers::Anyone);
            let renamed = amend(team, Some("Crew"), vec![], vec![]);
            let picked = regrant(team, None, to, add.clone());
            let (first, second) = match named_first {
                true => (&renamed, &picked),
                false => (&picked, &renamed),
            };
            done(&chain, first);
            done(&chain, second);
            let now = policy(&chain, team);
            assert_eq!((now.name.as_str(), &now.write), ("Crew", &write), "{to:?}");
        }
    }
}

#[test]
fn two_who_narrow_one_policy_at_once_both_have_their_person_on_it() {
    for from in [Writers::Anyone, Writers::Owner] {
        let chain = chain_of_three();
        let team = made(&chain, "ada", "Team", from);
        done(&chain, &regrant(team, None, Reach::Listed, vec![BOB]));
        done(&chain, &regrant(team, None, Reach::Listed, vec![CY]));
        assert_eq!(
            policy(&chain, team).write,
            Writers::Listed(vec![BOB, CY]),
            "the second pick starts from the list the first one made"
        );
        let without_bob = Op::Regrant {
            policy: team,
            name: None,
            to: Reach::Listed,
            add: Vec::new(),
            remove: vec![BOB],
        };
        done(&chain, &without_bob);
        assert_eq!(policy(&chain, team).write, Writers::Listed(vec![CY]));
    }
}

#[test]
fn a_change_to_a_policy_whose_items_went_elsewhere_is_refused_naming_where() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    let team = made(&chain, "ada", "Team", Writers::Owner);
    let crew = made(&chain, "ada", "Crew", Writers::Owner);
    let third = made(&chain, "ada", "Third", Writers::Owner);
    done(&chain, &relink("n/a", team));
    let switched = Op::Switch {
        from: team,
        to: crew,
    };
    done(&chain, &switched);
    let stands = (policy(&chain, team), revision(&chain, team));
    let where_to = format!("Crew (#{crew})");
    let edit = Op::Edit {
        policy: team,
        name: "Team".into(),
        write: Writers::Anyone,
    };
    let elsewhere = Op::Switch {
        from: team,
        to: third,
    };
    for op in [
        amend(team, None, vec![BOB], vec![]),
        regrant(team, None, Reach::Anyone, vec![]),
        edit,
        Op::Retire { policy: team },
        elsewhere.clone(),
    ] {
        refused(&chain, &op, &where_to);
    }
    done(&chain, &switched);
    assert_eq!(
        (policy(&chain, team), revision(&chain, team)),
        stands,
        "the same switch again applies and writes nothing"
    );
    let on = Op::Switch {
        from: crew,
        to: third,
    };
    done(&chain, &on);
    let now = format!("Third (#{third})");
    refused(&chain, &amend(team, None, vec![BOB], vec![]), &now);
    done(&chain, &elsewhere);
    assert_eq!(policy(&chain, team), stands.0, "its items went there");
    assert_eq!(effective(&chain, "n/a").unwrap().id, third);
}

#[test]
fn of_two_switches_between_the_same_two_policies_the_second_is_refused_and_no_loop_is_made() {
    let chain = chain();
    let one = made(&chain, "ada", "One", Writers::Owner);
    let other = made(&chain, "ada", "Other", Writers::Owner);
    let to = |from, to| Op::Switch { from, to };
    done(&chain, &to(one, other));
    refused(&chain, &to(other, one), &format!("#{one} is retired"));
    assert_eq!(policy(&chain, other).switched_to, None);
}

#[test]
fn a_policy_another_retired_still_takes_a_change_for_the_items_it_governs() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    let team = made(&chain, "ada", "Team", Writers::Owner);
    done(&chain, &relink("n/a", team));
    done(&chain, &Op::Retire { policy: team });
    done(&chain, &amend(team, None, vec![BOB], vec![]));
    let now = policy(&chain, team);
    assert!(now.retired, "a change brings back nothing");
    note(&chain, "bob", "n/a", Some("his")).unwrap();
    done(&chain, &relink("n/a", team));
    note(&chain, "ada", "n/b", Some("hers")).unwrap();
    refused(&chain, &relink("n/b", team), "is retired");
    let default = Op::SetDefault {
        scope: Scope::Global,
        policy: Some(team),
    };
    refused(&chain, &default, "is retired");
}

#[test]
fn a_change_already_made_applies_and_writes_nothing() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    let team = made(&chain, "ada", "Team", Writers::Listed(vec![BOB]));
    done(&chain, &relink("n/a", team));
    let stands = |chain: &MockChain| (policy(chain, team), revision(chain, team));
    let before = stands(&chain);
    let edit = Op::Edit {
        policy: team,
        name: "Team".into(),
        write: Writers::Listed(vec![BOB]),
    };
    for op in [
        amend(team, Some("Team"), vec![BOB], vec![CY]),
        regrant(team, Some("Team"), Reach::Listed, vec![BOB]),
        edit,
        relink("n/a", team),
        amend_item("n/a", vec![BOB], vec![CY], None),
        hand("n/a", ADA),
    ] {
        done(&chain, &op);
        assert_eq!(stands(&chain), before, "{op:?}");
        assert_eq!(record(&chain, "n/a").unwrap().policy, team, "{op:?}");
    }
    done(&chain, &Op::Retire { policy: team });
    let retired = stands(&chain);
    done(&chain, &Op::Retire { policy: team });
    assert_eq!(stands(&chain), retired);
}

#[test]
fn an_item_handed_over_twice_keeps_what_its_new_owner_made_of_it() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    done(&chain, &hand("n/a", BOB));
    let his = made(&chain, "bob", "His", Writers::Anyone);
    act(&chain, "bob", &relink("n/a", his)).unwrap();
    done(&chain, &hand("n/a", BOB));
    act(&chain, "bob", &hand("n/a", BOB)).unwrap();
    let record = record(&chain, "n/a").unwrap();
    assert_eq!((record.owner, record.policy), (BOB, his));
}

#[test]
fn two_who_change_who_writes_one_item_both_stand_and_no_other_item_moves() {
    for swapped in [false, true] {
        let chain = chain_of_three();
        let bot = Party::Program("bot".into());
        let team = made(&chain, "ada", "Team", Writers::Listed(vec![BOB]));
        for key in ["n/a", "n/b"] {
            note(&chain, "ada", key, Some("hers")).unwrap();
            done(&chain, &relink(key, team));
        }
        let without_bob = amend_item("n/a", vec![CY], vec![BOB], None);
        let with_bot = amend_item("n/a", vec![bot.clone()], vec![], None);
        let (first, second) = match swapped {
            false => (&without_bob, &with_bot),
            true => (&with_bot, &without_bob),
        };
        done(&chain, first);
        done(&chain, second);
        let now = effective(&chain, "n/a").unwrap().write;
        assert!(
            now.lets_the_same(&Writers::Listed(vec![CY, bot])),
            "bob is out and both who were let in are: {now:?}"
        );
        assert_eq!(effective(&chain, "n/b").unwrap().id, team);
        assert_eq!(policy(&chain, team).write, Writers::Listed(vec![BOB]));
    }
}

#[test]
fn an_item_links_to_the_policy_that_says_the_same_only_while_it_still_does() {
    let chain = chain_of_three();
    let both = made(&chain, "ada", "Both", Writers::Listed(vec![CY, BOB]));
    let bobs = made(&chain, "bob", "Both", Writers::Listed(vec![CY, BOB]));
    let made_for = |key: &str, like: PolicyId| {
        note(&chain, "ada", key, Some("hers")).unwrap();
        let team = made(&chain, "ada", "Team", Writers::Listed(vec![BOB]));
        done(&chain, &relink(key, team));
        done(&chain, &amend_item(key, vec![CY], vec![], Some(like)));
        let now = effective(&chain, key).unwrap();
        assert_eq!(now.write, policy(&chain, now.id).write);
        assert!(now.write.lets_the_same(&Writers::Listed(vec![BOB, CY])));
        now
    };
    assert_eq!(made_for("n/a", both).id, both);
    assert_eq!(made_for("n/b", bobs).id, both, "bobs is another owner's");
    done(&chain, &amend(both, None, vec![], vec![CY]));
    let its_own = made_for("n/c", both);
    assert_ne!(its_own.id, both, "it says something else now");
    assert_eq!(its_own.name, "n/c", "none of hers says so");
    done(&chain, &amend(both, None, vec![CY], vec![]));
    done(&chain, &Op::Retire { policy: both });
    assert_ne!(made_for("n/d", both).id, both, "it is retired");
    assert_ne!(made_for("n/e", 9999).id, 9999, "there is none");
}

#[test]
fn an_item_emptied_of_writers_is_its_owners_and_an_open_one_stays_open() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    done(&chain, &amend_item("n/a", vec![BOB], vec![], None));
    note(&chain, "bob", "n/a", Some("his")).unwrap();
    done(&chain, &amend_item("n/a", vec![], vec![BOB], None));
    assert_eq!(effective(&chain, "n/a").unwrap().write, Writers::Owner);
    let open = made(&chain, "ada", "Open", Writers::Anyone);
    done(&chain, &relink("n/a", open));
    done(&chain, &amend_item("n/a", vec![BOB], vec![CY], None));
    assert_eq!(effective(&chain, "n/a").unwrap().id, open);
}

#[test]
fn a_change_to_an_item_handed_over_meanwhile_is_refused_naming_whose_it_is() {
    let chain = chain();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    done(&chain, &hand("n/a", BOB));
    let late = act(&chain, "ada", &amend_item("n/a", vec![CY], vec![], None)).unwrap_err();
    assert_eq!(late.code, code::UNAUTHORIZED);
    assert!(late.message.contains("account 2's"), "{}", late.message);
    note(&chain, "bob", "n/a", None).unwrap();
    let gone = act(&chain, "bob", &amend_item("n/a", vec![CY], vec![], None)).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    assert_eq!(record(&chain, "n/a"), None, "a change brings back nothing");
}

#[test]
fn a_group_renamed_by_one_and_handed_on_by_another_is_both() {
    for renamed_first in [true, false] {
        let chain = chain();
        let vote = |op: &Op| chain.submit(Origin::Program("valset".into()), PROGRAM, op);
        let op = Op::CreateGroup {
            name: "Team".into(),
            manager: ADA,
            members: vec![1],
        };
        let group: GroupId = abi::decode(&act(&chain, "ada", &op).unwrap()).unwrap();
        let renamed = Op::AmendGroup {
            group,
            name: Some("Crew".into()),
            manager: None,
        };
        let handed = Op::AmendGroup {
            group,
            name: None,
            manager: Some(BOB),
        };
        let (first, second) = match renamed_first {
            true => (&renamed, &handed),
            false => (&handed, &renamed),
        };
        vote(first).unwrap();
        vote(second).unwrap();
        let both = Group {
            id: group,
            name: "Crew".into(),
            manager: BOB,
        };
        assert_eq!(
            ask(&chain, Query::Group { id: group }),
            Reply::Group(Some(both))
        );
        let late = act(&chain, "ada", &renamed).unwrap_err();
        assert_eq!(late.code, code::UNAUTHORIZED);
        assert!(late.message.contains("account 2"), "{}", late.message);
    }
}

#[test]
fn a_group_told_what_it_already_is_raises_no_policy_that_names_it() {
    let chain = chain();
    let op = Op::CreateGroup {
        name: "Team".into(),
        manager: ADA,
        members: vec![1],
    };
    let group: GroupId = abi::decode(&act(&chain, "ada", &op).unwrap()).unwrap();
    let listing = made(
        &chain,
        "ada",
        "listing",
        Writers::Listed(vec![Party::Group(group)]),
    );
    let before = revision(&chain, listing);
    let same_members = Op::SetMembers {
        group,
        add: vec![1],
        remove: vec![1, 2],
    };
    let same_group = Op::EditGroup {
        group,
        name: "Team".into(),
        manager: ADA,
    };
    let same_name = Op::AmendGroup {
        group,
        name: Some("Team".into()),
        manager: None,
    };
    for op in [same_members, same_group, same_name] {
        done(&chain, &op);
        assert_eq!(revision(&chain, listing), before, "{op:?}");
    }
}

fn set_item(key: &str, write: Writers, like: Option<PolicyId>) -> Op {
    Op::SetItem {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
        name: key.into(),
        write,
        like,
    }
}

#[test]
fn an_items_writers_are_said_whole_by_its_owner_or_by_the_program_whose_key_it_is() {
    let chain = chain_of_three();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    note(&chain, "ada", "n/b", Some("hers")).unwrap();
    let team = made(&chain, "ada", "Team", Writers::Listed(vec![BOB]));
    done(&chain, &relink("n/a", team));
    done(&chain, &relink("n/b", team));

    done(&chain, &set_item("n/a", Writers::Listed(vec![CY]), None));
    let set = effective(&chain, "n/a").unwrap();
    assert_eq!(set.write, Writers::Listed(vec![CY]));
    assert_eq!((set.owner, set.name.as_str()), (ADA, "n/a"));
    assert_eq!(effective(&chain, "n/b").unwrap().id, team);

    let by_its_program = |write, like| {
        let op = set_item("n/a", write, like);
        chain.submit(Origin::Program("notes".into()), PROGRAM, &op)
    };
    by_its_program(Writers::Listed(vec![BOB]), Some(team)).unwrap();
    assert_eq!(effective(&chain, "n/a").unwrap().id, team);
    by_its_program(Writers::Listed(vec![BOB]), None).unwrap();
    assert_eq!(
        effective(&chain, "n/a").unwrap().id,
        team,
        "an item that says so already is left as it is"
    );
    by_its_program(Writers::Listed(Vec::new()), None).unwrap();
    assert_eq!(effective(&chain, "n/a").unwrap().write, Writers::Owner);
    by_its_program(Writers::Anyone, None).unwrap();
    assert_eq!(effective(&chain, "n/a").unwrap().write, Writers::Anyone);
}

#[test]
fn an_items_writers_are_not_set_by_whoever_it_lets_write_nor_by_another_program() {
    let chain = chain_of_three();
    note(&chain, "ada", "n/a", Some("hers")).unwrap();
    done(&chain, &set_item("n/a", Writers::Listed(vec![BOB]), None));
    let taking = set_item("n/a", Writers::Listed(vec![CY]), None);
    let by_a_writer = act(&chain, "bob", &taking).unwrap_err();
    let another = Origin::Program("bot".into());
    let by_another_program = chain.submit(another, PROGRAM, &taking).unwrap_err();
    an_agent_run_by(&chain, 103, "notes");
    let relayed = chain.submit_acting("notes", 103, PROGRAM, &taking);
    let relayed_by_its_program = relayed.unwrap_err();
    for error in [by_a_writer, by_another_program, relayed_by_its_program] {
        assert_eq!(error.code, code::UNAUTHORIZED, "{}", error.message);
    }
    let stands = effective(&chain, "n/a").unwrap();
    assert_eq!(stands.write, Writers::Listed(vec![BOB]));
}
