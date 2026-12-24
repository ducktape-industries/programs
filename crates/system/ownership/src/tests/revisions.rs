// Revisions: one edit sequence stamps every policy and group write, and a policy's revision is
// the largest stamp on it, on the policies its switches lead to and on the groups they name.

use super::*;

fn revision(chain: &MockChain, policy: PolicyId) -> Option<u64> {
    let Reply::Revision(revision) = ask(chain, Query::Revision { policy }) else {
        panic!("Revision answers a revision")
    };
    revision
}

fn team(chain: &MockChain, members: Vec<AccountNumber>) -> GroupId {
    let op = Op::CreateGroup {
        name: "team".into(),
        manager: ADA,
        members,
    };
    abi::decode(&act(chain, "ada", &op).unwrap()).unwrap()
}

fn edit(chain: &MockChain, policy: PolicyId, write: Writers) {
    let op = Op::Edit {
        policy,
        name: "edited".into(),
        write,
    };
    act(chain, "ada", &op).unwrap();
}

#[test]
fn an_edit_raises_its_policys_revision_and_no_other() {
    let chain = chain();
    let mine = made(&chain, "ada", "mine", Writers::Owner);
    let other = made(&chain, "ada", "other", Writers::Anyone);
    let mine_before = revision(&chain, mine).unwrap();
    let other_before = revision(&chain, other).unwrap();
    edit(&chain, mine, Writers::Listed(vec![BOB]));
    let mine_edited = revision(&chain, mine).unwrap();
    assert!(mine_edited > mine_before);
    let amend = Op::Amend {
        policy: mine,
        name: None,
        add: Vec::new(),
        remove: vec![BOB],
    };
    act(&chain, "ada", &amend).unwrap();
    assert!(revision(&chain, mine).unwrap() > mine_edited);
    assert_eq!(revision(&chain, other), Some(other_before));
    assert_eq!(revision(&chain, 9999), None, "no such policy");
}

#[test]
fn a_member_change_raises_every_policy_naming_the_group() {
    let chain = chain();
    let team = team(&chain, vec![1]);
    let listing = made(
        &chain,
        "ada",
        "listing",
        Writers::Listed(vec![Party::Group(team)]),
    );
    let unrelated = made(&chain, "ada", "unrelated", Writers::Owner);
    let listing_before = revision(&chain, listing).unwrap();
    let unrelated_before = revision(&chain, unrelated).unwrap();
    let add = Op::SetMembers {
        group: team,
        add: vec![2],
        remove: Vec::new(),
    };
    act(&chain, "ada", &add).unwrap();
    let added = revision(&chain, listing).unwrap();
    assert!(added > listing_before);
    assert_eq!(revision(&chain, unrelated), Some(unrelated_before));
    let rename = Op::EditGroup {
        group: team,
        name: "renamed".into(),
        manager: ADA,
    };
    act(&chain, "ada", &rename).unwrap();
    assert!(revision(&chain, listing).unwrap() > added);
}

#[test]
fn a_switch_raises_the_policy_switched_from_and_follows_where_it_leads() {
    let chain = chain();
    let from = made(&chain, "ada", "from", Writers::Owner);
    let to = made(&chain, "ada", "to", Writers::Anyone);
    let before = revision(&chain, from).unwrap();
    act(&chain, "ada", &Op::Switch { from, to }).unwrap();
    let switched = revision(&chain, from).unwrap();
    assert!(switched > before);
    edit(&chain, to, Writers::Owner);
    assert!(
        revision(&chain, from).unwrap() > switched,
        "an edit of the policy a switch leads to raises the switched one"
    );
}
