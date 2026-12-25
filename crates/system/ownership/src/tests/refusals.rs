//! What a refused account reads: the item by its key's own text and its key whole, whose it is, and
//! where that owner is asked.
use super::*;

const TO_ADA: &str = "Ask account 1 through o/approvals to sign this op";

fn asking_chain() -> MockChain {
    chain_with(MockHost::roles_with(abi::role::APPROVALS, "o/approvals"))
}

fn refused(chain: &MockChain, who: &str, op: &Op) -> Error {
    let refused = act(chain, who, op).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{refused}");
    refused
}

#[test]
fn a_refused_write_names_the_item_its_key_and_both_ways_on() {
    let chain = asking_chain();
    note(&chain, "ada", "n/plan", Some("hers")).unwrap();
    let said = note(&chain, "bob", "n/plan", Some("his"))
        .unwrap_err()
        .message;
    let key = r#"{"utf8":"n/plan"}"#;
    for part in [
        "account 2 may not write n/plan, a ",
        "it is account 1's, and its policy Only me",
        "lets its owner alone write it",
        "An AmendItem with add account 2",
        &format!("The item's key is {key}"),
    ] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(said.ends_with(TO_ADA), "{said}");
    let team = made(
        &chain,
        "ada",
        "team",
        Writers::Listed(vec![Party::Program("bot".into())]),
    );
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"n/plan".to_vec(),
        policy: team,
    };
    act(&chain, "ada", &relink).unwrap();
    let said = note(&chain, "bob", "n/plan", Some("his"))
        .unwrap_err()
        .message;
    assert!(said.contains("does not list account 2"), "{said}");
    assert!(said.contains("An AmendItem with add account 2"), "{said}");
    assert!(said.contains(&format!("Amend of policy {team}")), "{said}");
}

#[test]
fn a_change_of_what_another_owns_is_sent_to_its_owner() {
    let chain = asking_chain();
    note(&chain, "ada", "n/plan", Some("hers")).unwrap();
    let team = made(&chain, "ada", "team", Writers::Owner);
    let group = Op::CreateGroup {
        name: "crew".into(),
        manager: ADA,
        members: vec![1],
    };
    let crew: GroupId = abi::decode(&act(&chain, "ada", &group).unwrap()).unwrap();
    let key = b"n/plan".to_vec();
    let program = "notes".to_owned();
    for op in [
        Op::Retire { policy: team },
        Op::Transfer {
            program: program.clone(),
            key: key.clone(),
            to: BOB,
        },
        Op::Relink {
            program,
            key,
            policy: team,
        },
        Op::AmendItem {
            program: "notes".into(),
            key: b"n/plan".to_vec(),
            name: "plan".into(),
            add: vec![BOB],
            remove: Vec::new(),
            like: None,
        },
        Op::SetMembers {
            group: crew,
            add: vec![2],
            remove: Vec::new(),
        },
        Op::CreateFor {
            owner: ADA,
            name: "hers".into(),
            write: Writers::Owner,
        },
    ] {
        let said = refused(&chain, "bob", &op).message;
        assert!(said.ends_with(TO_ADA), "{op:?}: {said}");
    }
    let named = refused(&chain, "ada", &Op::NameOwners { group: crew }).message;
    assert!(named.contains("vote for the ownership role"), "{named}");
    assert!(
        named.contains("Ask the validators through o/approvals"),
        "{named}"
    );
}

#[test]
fn a_key_a_program_keeps_nothing_at_says_where_keys_are_read() {
    let chain = asking_chain();
    let relink = Op::Relink {
        program: "notes".into(),
        key: b"plan".to_vec(),
        policy: 1,
    };
    let said = act(&chain, "ada", &relink).unwrap_err();
    assert_eq!(said.code, code::NOT_FOUND);
    assert!(said.message.contains("Linked"), "{said}");
}

#[test]
fn a_key_copied_without_its_closing_bytes_is_answered_with_the_whole_one() {
    let chain = asking_chain();
    note(&chain, "ada", "n/plan\0\0", Some("hers")).unwrap();
    let relink = |key: &[u8]| Op::Relink {
        program: "notes".into(),
        key: key.to_vec(),
        policy: made(&chain, "ada", "team", Writers::Anyone),
    };
    let said = act(&chain, "ada", &relink(b"n/plan")).unwrap_err();
    let whole = r#"{"utf8":"n/plan\u0000\u0000"}"#;
    assert_eq!(said.code, code::NOT_FOUND);
    assert!(said.message.contains(whole), "{said}");
    act(&chain, "ada", &relink(b"n/plan\0\0")).unwrap();
}

#[test]
fn an_item_named_as_people_name_it_is_answered_with_its_key_and_never_taken_for_anyones() {
    let chain = asking_chain();
    note(&chain, "ada", "n/a/plan\0\0", Some("hers")).unwrap();
    note(&chain, "ada", "n//shared/plan\0\0", Some("hers")).unwrap();
    let effective = |key: &[u8]| Query::Effective {
        program: "notes".into(),
        key: key.to_vec(),
    };
    let asked = |key| chain.query::<Query, Reply>(PROGRAM, &effective(key));
    let said = asked(b"/shared/plan").unwrap_err();
    assert_eq!(said.code, code::NOT_FOUND);
    let whole = r#"{"utf8":"n//shared/plan\u0000\u0000"}"#;
    assert!(said.message.contains(whole), "{said}");
    let hand_over = Op::Transfer {
        program: "notes".into(),
        key: b"/shared/plan".to_vec(),
        to: BOB,
    };
    let said = act(&chain, "ada", &hand_over).unwrap_err();
    assert_eq!(said.code, code::NOT_FOUND);
    assert!(said.message.contains(whole), "{said}");
    for nothing in [&b"/shared"[..], b"n//shared/other\0\0"] {
        assert_eq!(asked(nothing).unwrap(), Reply::Policy(None));
    }
}

#[test]
fn an_item_of_a_programs_own_account_sends_no_one_to_ask_it() {
    let chain = adopting();
    send(&chain, &Adopting::Page("n/paged".into())).unwrap();
    let writes = Adopting::Write("n/paged".into());
    let relinks = Op::Relink {
        program: "adopter".into(),
        key: b"n/paged".to_vec(),
        policy: 1,
    };
    let adopters_own = identity_contract::Kind::System("adopter".into());
    let nobody = identity_contract::nobody_signs_for(102, &adopters_own).unwrap();
    for said in [
        chain.submit(by("bob"), "adopter", &writes).unwrap_err(),
        refused(&chain, "bob", &relinks),
    ] {
        assert!(said.message.contains(&nobody), "{said}");
        assert!(!said.message.contains("Ask account"), "{said}");
    }
}

#[test]
fn amend_is_named_only_where_the_items_owner_owns_the_policy() {
    let chain = adopting();
    let room = Rule::List {
        at: "room".into(),
        write: Writers::Listed(vec![Party::Program("bot".into())]),
        by: ADA,
    };
    for key in ["n/hers", "n/his"] {
        let write = Adopting::Write(key.into());
        chain
            .submit(Origin::Program("adopter".into()), "adopter", &write)
            .unwrap();
    }
    let items = vec![item("n/hers", ADA, room.clone()), item("n/his", BOB, room)];
    send(&chain, &Adopting::Adopt(items)).unwrap();
    let refused_write = |who, key: &str| {
        let write = Adopting::Write(key.into());
        chain
            .submit(by(who), "adopter", &write)
            .unwrap_err()
            .message
    };
    let to_her = refused_write("bob", "n/hers");
    assert!(to_her.contains("Amend of policy"), "{to_her}");
    let to_him = refused_write("ada", "n/his");
    assert!(
        to_him.contains("An AmendItem with add account 1"),
        "{to_him}"
    );
    assert!(!to_him.contains("Amend of policy"), "{to_him}");
}
