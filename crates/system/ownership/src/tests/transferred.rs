//! What a transfer does to who may write an item: it leaves its former owner's policy, whatever
//! they make of that policy later, for the one a new item of its new owner would get.
use super::*;

const CY: Party = Party::Account(3);

fn chain_of_three() -> MockChain {
    let chain = chain();
    chain.hold(b"cy".to_vec(), 3);
    chain
}

fn hand(chain: &MockChain, from: &str, key: &str, to: Party) {
    let transfer = Op::Transfer {
        program: "notes".into(),
        key: key.as_bytes().to_vec(),
        to,
    };
    act(chain, from, &transfer).unwrap();
}

fn refused(chain: &MockChain, who: &str, key: &str, when: &str) {
    let written = note(chain, who, key, Some("theirs"));
    let code = written.map_err(|refusal| refusal.code);
    assert_eq!(code, Err(code::UNAUTHORIZED.into()), "{who} {when}");
}

fn linked_to(chain: &MockChain, policy: PolicyId) -> Vec<Vec<u8>> {
    let page = PageRequest::default();
    let Reply::Linked(linked) = ask(chain, Query::Linked { policy, page }) else {
        panic!("Linked answers its items")
    };
    linked.items.into_iter().map(|item| item.key).collect()
}

fn only_me_of(chain: &MockChain, owner: Party) -> Option<PolicyId> {
    let Reply::OnlyMe(policy) = ask(chain, Query::OnlyMe { owner }) else {
        panic!("OnlyMe answers OnlyMe")
    };
    policy
}

#[test]
fn a_former_owner_and_whom_they_let_in_never_write_an_item_they_handed_over() {
    let chain = chain_of_three();
    let team = made(&chain, "ada", "team", Writers::Listed(vec![CY]));
    default(&chain, "ada", Scope::Global, Some(team));
    note(&chain, "ada", "n/given", Some("hers")).unwrap();
    note(&chain, "ada", "n/kept", Some("hers")).unwrap();
    note(&chain, "cy", "n/given", Some("cy's")).unwrap();
    hand(&chain, "ada", "n/given", BOB);
    let still_out = |when: &str| {
        refused(&chain, "ada", "n/given", when);
        refused(&chain, "cy", "n/given", when);
    };
    still_out("once it is handed over");
    let edit = |write| Op::Edit {
        policy: team,
        name: "team".into(),
        write,
    };
    act(&chain, "ada", &edit(Writers::Listed(vec![ADA, CY]))).unwrap();
    still_out("once ada lists herself");
    act(&chain, "ada", &edit(Writers::Anyone)).unwrap();
    still_out("once ada opens her policy");
    let loose = made(&chain, "ada", "loose", Writers::Anyone);
    let switch = Op::Switch {
        from: team,
        to: loose,
    };
    act(&chain, "ada", &switch).unwrap();
    still_out("once ada switches her policy to an open one");
    note(&chain, "bob", "n/given", Some("his")).unwrap();
    note(&chain, "cy", "n/kept", Some("cy's")).unwrap();
}

#[test]
fn an_item_handed_over_links_to_the_policy_a_new_item_of_its_new_owner_gets() {
    let chain = chain_of_three();
    let team = made(&chain, "ada", "team", Writers::Listed(vec![CY]));
    default(&chain, "ada", Scope::Global, Some(team));
    for key in ["n/plain", "n/by-kind"] {
        note(&chain, "ada", key, Some("hers")).unwrap();
    }
    hand(&chain, "ada", "n/plain", BOB);
    let only_bob = only_me_of(&chain, BOB).expect("the hand-over makes bob's Only me");
    let handed = |policy| Record {
        owner: BOB,
        policy,
        kind: Some("test.note".into()),
    };
    assert_eq!(record(&chain, "n/plain"), Some(handed(only_bob)));
    let [everything, his_notes] = [("everything", ADA), ("his notes", CY)]
        .map(|(name, writer)| made(&chain, "bob", name, Writers::Listed(vec![writer])));
    default(&chain, "bob", Scope::Global, Some(everything));
    default(
        &chain,
        "bob",
        Scope::Kind("test.note".into()),
        Some(his_notes),
    );
    hand(&chain, "ada", "n/by-kind", BOB);
    assert_eq!(record(&chain, "n/by-kind"), Some(handed(his_notes)));
    note(&chain, "cy", "n/by-kind", Some("bob lists cy")).unwrap();
    refused(&chain, "ada", "n/by-kind", "whom bob's policy leaves out");
    assert!(linked_to(&chain, team).is_empty());
    assert_eq!(linked_to(&chain, only_bob), [b"n/plain".to_vec()]);
    assert_eq!(linked_to(&chain, his_notes), [b"n/by-kind".to_vec()]);
}
