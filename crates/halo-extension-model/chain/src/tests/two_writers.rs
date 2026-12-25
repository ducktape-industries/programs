//! Two members of the owners group who move one provider's accounts from the same list, in either
//! order and late, and beside model moving an account itself.
use super::*;

fn ahead(chain: &MockChain, name: &str, of: &str) -> Result<Vec<u8>, Error> {
    let op = Op::Ahead {
        provider: "anthropic".into(),
        name: name.into(),
        of: of.into(),
    };
    chain.submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &op)
}

fn owned() -> MockChain {
    let mut chain = chain();
    let group = owners_group(&mut chain);
    let named = ownership::Op::NameOwners { group };
    let vote = Origin::Program("valset".into());
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    for name in ["a", "b", "c", "d"] {
        say(&chain, OWNER_KEY, NODE, name);
    }
    chain
}

#[test]
fn two_moves_from_one_list_both_stand_and_a_second_press_changes_nothing() {
    let chain = owned();
    ahead(&chain, "d", "a").unwrap();
    ahead(&chain, "c", "b").unwrap();
    assert_eq!(order(&chain), ["d", "a", "c", "b"]);
    ahead(&chain, "c", "b").unwrap();
    ahead(&chain, "d", "a").unwrap();
    assert_eq!(
        order(&chain),
        ["d", "a", "c", "b"],
        "pressed again, each stands ahead already"
    );
}

#[test]
fn an_account_moved_up_while_the_list_moved_never_falls_behind_the_one_it_passes() {
    let chain = owned();
    move_as(&chain, OWNER_KEY, "a", 3).unwrap();
    assert_eq!(order(&chain), ["b", "c", "d", "a"]);
    ahead(&chain, "c", "b").unwrap();
    assert_eq!(order(&chain), ["c", "b", "d", "a"]);
    ahead(&chain, "b", "a").unwrap();
    assert_eq!(
        order(&chain),
        ["c", "b", "d", "a"],
        "b was right behind a as its mover saw it, and stands before a now"
    );
}

#[test]
fn a_move_past_an_account_gone_meanwhile_is_refused_naming_it() {
    let chain = owned();
    let remove = Op::Remove {
        provider: "anthropic".into(),
        name: "b".into(),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, PROGRAM, &remove).unwrap();
    for (name, of) in [("c", "b"), ("b", "a")] {
        let refused = ahead(&chain, name, of).unwrap_err();
        assert_eq!(refused.code, code::NOT_FOUND);
        assert!(refused.message.contains("account b"), "{}", refused.message);
    }
    assert_eq!(order(&chain), ["a", "c", "d"]);

    let stranger = Op::Ahead {
        provider: "anthropic".into(),
        name: "d".into(),
        of: "a".into(),
    };
    let other = Origin::Signed(OTHER_KEY.to_vec());
    let refused = chain.submit(other, PROGRAM, &stranger).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}
