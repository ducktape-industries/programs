//! Two who change one key's list from what each of them read: what both changed stands, and a
//! change already made writes nothing.

use super::*;

fn amend(
    chain: &MockChain,
    account: u64,
    key: &str,
    add: &[u64],
    remove: &[u64],
) -> Result<Vec<u8>, Error> {
    let parties = |accounts: &[u64]| accounts.iter().copied().map(Party::Account).collect();
    let op = Op::Amend {
        program: "notes".into(),
        key: key.into(),
        add: parties(add),
        remove: parties(remove),
    };
    chain.submit(signed(account), PROGRAM, &op)
}

fn listed(accounts: &[u64]) -> Ownership {
    Ownership::Listed(accounts.iter().copied().map(Party::Account).collect())
}

fn list_at(key: &str, list: Ownership) -> Vec<(String, Ownership)> {
    vec![(key.to_owned(), list)]
}

#[test]
fn two_who_change_one_keys_list_both_stand_whichever_came_first() {
    for swapped in [false, true] {
        let chain = chain();
        own(&chain, ADA, "docs", None);
        set(&chain, ADA, "docs", Some(listed(&[BEA]))).unwrap();
        let without_bea = || amend(&chain, ADA, "docs", &[], &[BEA]).unwrap();
        let with_cy = || amend(&chain, ADA, "docs", &[CY], &[]).unwrap();
        match swapped {
            false => (without_bea(), with_cy()),
            true => (with_cy(), without_bea()),
        };
        assert_eq!(lists_of(&chain, "notes"), list_at("docs", listed(&[CY])));
    }
}

#[test]
fn a_change_starts_from_the_list_that_decides_the_key_and_makes_it_its_own() {
    let chain = chain();
    own(&chain, ADA, "docs", Some(listed(&[BEA])));
    own(&chain, ADA, "docs/a", None);
    amend(&chain, ADA, "docs/a", &[CY], &[]).unwrap();
    let own_list = list_at("docs/a", listed(&[BEA, CY]));
    assert_eq!(lists_of(&chain, "notes"), own_list);
    amend(&chain, ADA, "docs/a", &[], &[BEA, CY]).unwrap();
    let emptied = list_at("docs/a", Ownership::Owner);
    assert_eq!(lists_of(&chain, "notes"), emptied, "its owner alone");
}

#[test]
fn a_change_already_made_or_to_a_key_anyone_writes_sets_no_list() {
    let chain = chain();
    own(&chain, ADA, "docs", Some(listed(&[BEA])));
    amend(&chain, ADA, "docs", &[BEA], &[CY]).unwrap();
    own(&chain, ADA, "open", None);
    amend(&chain, ADA, "open", &[BEA], &[]).unwrap();
    assert!(lists_of(&chain, "notes").is_empty());
    write(&chain, CY, "open").unwrap();
}

#[test]
fn a_change_is_the_owners_and_names_only_accounts_that_exist() {
    let chain = chain();
    own(&chain, ADA, "docs", Some(Ownership::Owner));
    let theirs = amend(&chain, BEA, "docs", &[BEA], &[]);
    assert_eq!(refused(theirs), code::UNAUTHORIZED);
    let unknown = amend(&chain, ADA, "docs", &[77], &[]);
    assert_eq!(refused(unknown), code::NOT_FOUND);
    let none = amend(&chain, ADA, "gone", &[BEA], &[]);
    assert_eq!(refused(none), code::UNAUTHORIZED);
    assert!(lists_of(&chain, "notes").is_empty());
}
