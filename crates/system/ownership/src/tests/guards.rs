// What counts, sent by somebody who has a guard: by that guard alone.

use super::*;

const FACE: &str = "ada's face";

#[test]
fn whoever_has_a_guard_hands_something_on_and_changes_a_team_by_it_alone() {
    let chain = chain();
    note(&chain, "ada", "n/1", Some("the menu")).unwrap();
    let team = Op::CreateGroup {
        name: "kitchen".into(),
        manager: ADA,
        members: vec![1],
    };
    let group: GroupId = abi::decode(&act(&chain, "ada", &team).unwrap()).unwrap();
    chain.hold(FACE.as_bytes().to_vec(), 1);
    let answers = chain.identity_answers().unwrap();
    identity_role::mock::guard(answers, 1, FACE.as_bytes());

    let set = |add: &[AccountNumber], remove: &[AccountNumber]| Op::SetMembers {
        group,
        add: add.to_vec(),
        remove: remove.to_vec(),
    };
    let whole = Op::EditGroup {
        group,
        name: "kitchen".into(),
        manager: ADA,
    };
    let amend = |name: Option<&str>, manager| Op::AmendGroup {
        group,
        name: name.map(str::to_owned),
        manager,
    };
    let transfer = Op::Transfer {
        program: "notes".into(),
        key: b"n/1".to_vec(),
        to: BOB,
    };
    let counted = [
        set(&[2], &[]),
        set(&[], &[2]),
        whole,
        amend(None, Some(BOB)),
        transfer,
    ];
    for op in &counted {
        let refused = act(&chain, "ada", op).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED, "{op:?}");
        assert!(
            refused.message.contains("checked that it's you"),
            "{refused}"
        );
    }
    assert_eq!(record(&chain, "n/1").unwrap().owner, ADA);

    act(&chain, "ada", &amend(Some("the kitchen"), None)).unwrap();
    let lets = |write| Op::SetItem {
        program: "notes".into(),
        key: b"n/1".to_vec(),
        name: "the menu".into(),
        write,
        like: None,
    };
    act(&chain, "ada", &lets(Writers::Listed(vec![BOB]))).unwrap();
    act(&chain, "ada", &lets(Writers::Owner)).unwrap();

    for op in &counted {
        act(&chain, FACE, op).unwrap();
    }
    assert_eq!(record(&chain, "n/1").unwrap().owner, BOB);
    act(&chain, "bob", &set(&[1], &[])).unwrap();
}
