//! What a policy's and a group's links read as, and that an op which names one is told by its link.
use describe::Value;
use store::labels::LinkPreviews;

use super::*;
use crate::describe as described;

fn label(chain: &MockChain, path: [&str; 2]) -> Option<String> {
    let asked = LinkPreviews {
        paths: vec![path.map(str::to_owned).to_vec()],
        page: PageRequest::first(1),
    };
    let Reply::LinkPreviews(mut labels) = ask(chain, Query::LinkPreviews(asked)) else {
        panic!("LinkPreviews answers labels")
    };
    labels.items.remove(0).1
}

fn of_policy(chain: &MockChain, id: PolicyId) -> String {
    let id = id.to_string();
    label(chain, ["policy", &id]).expect("a policy that is kept has a label")
}

fn team(chain: &MockChain) -> GroupId {
    let op = Op::CreateGroup {
        name: "Finance".into(),
        manager: ADA,
        members: vec![2],
    };
    abi::decode(&act(chain, "ada", &op).unwrap()).unwrap()
}

#[test]
fn a_policy_reads_as_who_may_write_by_it_whatever_its_name_says() {
    let chain = chain();
    let team = team(&chain);
    let named = format!("Finance (group #{team})");
    for (write, who) in [
        (Writers::Anyone, "anyone".to_owned()),
        (Writers::Owner, "only account 1".to_owned()),
        (
            Writers::Listed(vec![BOB, Party::Group(team), Party::Vote]),
            format!("account 1, account 2, {named}, whoever approves changes here"),
        ),
    ] {
        let id = made(&chain, "ada", "Only me", write);
        let said = format!("{who} may write · Only me (#{id})");
        assert_eq!(of_policy(&chain, id), said);
    }
    assert_eq!(label(&chain, ["group", &team.to_string()]), Some(named));
}

#[test]
fn a_policy_whose_items_were_switched_reads_as_who_may_write_them_now() {
    let chain = chain();
    let from = made(&chain, "ada", "Mine", Writers::Owner);
    let to = made(&chain, "ada", "Everyone's", Writers::Anyone);
    act(&chain, "ada", &Op::Switch { from, to }).unwrap();
    let said = format!("anyone may write · Mine (#{from})");
    assert_eq!(of_policy(&chain, from), said);
}

#[test]
fn a_link_to_nothing_kept_has_no_label() {
    let chain = chain();
    for path in [
        ["policy", "99"],
        ["group", "99"],
        ["policy", "mine"],
        ["item", "1"],
    ] {
        assert_eq!(label(&chain, path), None, "{path:?}");
    }
}

#[test]
fn an_op_names_a_policy_by_the_link_its_reader_can_ask_about() {
    let relink = Op::Relink {
        program: "ducktape-industries/files".into(),
        key: b"p/home/ada\0\0".to_vec(),
        policy: 1,
    };
    let said = described(&relink);
    assert_eq!(
        said.title,
        "Change who may write · ducktape-industries/files"
    );
    let policy = said.fields.iter().find(|field| field.label == "policy");
    let linked = Value::Item {
        program: PROGRAM.into(),
        path: vec!["policy".into(), "1".into()],
        said: "#1".into(),
    };
    assert_eq!(policy.map(|field| &field.value), Some(&linked));
}
