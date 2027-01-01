//! Who can start an agent's conversations (`policies.rs`): the rows say
//! what ownership records, or harness's own rule while nobody claimed them, the manager claims an
//! agent's conversations nobody holds, and what the reader may start is harness's answer.
use super::*;
use ownership_role::{Grouped, Letting, Of, Owned, Party, Policy, WhichGroup, Writers};

type Held = (Vec<u8>, u64, Policy);

fn a_policy(id: u64, owner: u64, name: &str, write: Writers) -> Policy {
    Policy {
        id,
        owner: Party::Account(owner),
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

fn scouts() -> Vec<u8> {
    harness::owned_key(SCOUT)
}

fn ruled(owner: Party, policy: &Policy, lets: Vec<u64>) -> Owned {
    let is_let = |account: &u64| {
        let party = Party::Account(*account);
        let by_policy = match &policy.write {
            Writers::Anyone => true,
            Writers::Owner => false,
            Writers::Listed(parties) => parties.contains(&party),
        };
        by_policy | (owner == party)
    };
    Owned {
        lets: lets.into_iter().filter(is_let).collect(),
        owner: owner.clone(),
        policy: policy.id,
        policy_owner: policy.owner.clone(),
        name: policy.name.clone(),
        write: policy.write.clone(),
        retired: policy.retired,
        revision: 0,
    }
}

fn owned(cx: &TestAppContext, records: Vec<Held>, policies: Vec<Policy>) {
    cx.host()
        .handle::<Query<ownership_role::Contract>>(move |query| {
            Ok(match query {
                ownership_role::Query::Rule { of, lets } => {
                    let governs = match of {
                        Of::Item { key, .. } => {
                            let held = records.iter().find(|(held, ..)| *held == key);
                            held.map(|(_, owner, policy)| (Party::Account(*owner), policy))
                        }
                        Of::Policy(id) => {
                            let held = records.iter().map(|(.., policy)| policy);
                            let named = held.chain(&policies).find(|policy| policy.id == id);
                            named.map(|policy| (policy.owner.clone(), policy))
                        }
                    };
                    let rule = governs.map(|(owner, policy)| ruled(owner, policy, lets));
                    ownership_role::Reply::Rule(rule.as_ref().map(Open::of))
                }
                ownership_role::Query::Policies { .. } => {
                    ownership_role::Reply::Policies(page(policies.clone()))
                }
                ownership_role::Query::GroupWith { of, .. } => {
                    let kitchen = Grouped {
                        id: 4,
                        name: "kitchen".into(),
                        manager: Party::Account(1),
                        members: rows(Vec::new()),
                    };
                    let is_kitchen = of == WhichGroup::Number(4);
                    let group = is_kitchen.then(|| Open::of(&kitchen));
                    ownership_role::Reply::GroupWith(group)
                }
            })
        });
    cx.host()
        .handle::<Submit<ownership_role::Contract>>(|_| Ok(applied(Vec::new())));
}

fn harness_takes(cx: &TestAppContext) {
    cx.host()
        .handle::<Submit<harness::Harness>>(|_| Ok(applied(Vec::new())));
}

fn open(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

#[test]
fn an_agents_page_says_who_starts_its_conversations_and_its_manager_claims_them() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    harness_takes(&cx);
    open(&mut cx, "agent-12");
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(
        cx.has_text("Who can start its conversations"),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.has_text("Its manager and the workspace's owners"),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    open(&mut cx, "agent-claim");
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [harness::Op::ClaimConversations { agent: SCOUT }]
    );
    let (mut cx, _) = seated(Net::default(), ADA);
    open(&mut cx, "agent-12");
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(
        cx.find("agent-claim").is_none(),
        "only its manager claims them"
    );
}

#[test]
fn a_reader_the_conversations_policy_lists_starts_them_and_a_claimed_agent_offers_no_claim() {
    let team = a_policy(5, EDDY, "Team", Writers::Listed(vec![Party::Account(ADA)]));
    let net = Net {
        starters: vec![ADA],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, ADA);
    owned(
        &cx,
        vec![(scouts(), EDDY, team.clone())],
        vec![team.clone()],
    );
    open(&mut cx, "agent-12");
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(cx.has_text("Eddy and Ada"), "{:?}", cx.texts());
    assert!(
        cx.find("agent-new-thread").is_some(),
        "harness admits Ada, whom the policy lists"
    );
    let (mut cx, _) = seated(Net::default(), EDDY);
    owned(&cx, vec![(scouts(), EDDY, team.clone())], vec![team]);
    open(&mut cx, "agent-12");
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(cx.has_text("You and Ada"), "{:?}", cx.texts());
    assert!(cx.find("agent-claim").is_none(), "Eddy holds them already");
}

#[test]
fn on_a_phone_the_manager_claims_from_the_agents_sheet_and_back_closes_a_policy_sheet() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    harness_takes(&cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    open(&mut cx, "agent-12");
    cx.simulate_click("agent-tab-conversations");
    cx.run_until_parked();
    assert!(
        cx.has_text("Who can start its conversations"),
        "{:?}",
        cx.texts()
    );
    open(&mut cx, "agent-actions");
    open(&mut cx, "agent-sheet-claim");
    assert_eq!(
        cx.host().requests::<Submit<harness::Harness>>(),
        [harness::Op::ClaimConversations { agent: SCOUT }]
    );
    let mine = a_policy(4, EDDY, "Only me", Writers::Owner);
    let (mut cx, _) = seated(Net::default(), EDDY);
    owned(&cx, vec![(scouts(), EDDY, mine.clone())], vec![mine]);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    open(&mut cx, "agent-12");
    open(&mut cx, "agent-tab-conversations");
    open(&mut cx, "agent-conversations-policy");
    assert!(cx.find("agent-conversations-policy/sheet").is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("agent-conversations-policy/sheet").is_none());
    assert!(
        cx.find("agent-page").is_some(),
        "Back closed the sheet, not the page"
    );
}

#[test]
fn an_edit_of_who_may_change_the_file_sends_who_comes_and_goes_and_not_the_list_it_read() {
    let path = "/home/Eddy/agents/scout.md";
    let listed = Writers::Listed(vec![Party::Account(ADA)]);
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    let ours = a_policy(5, EDDY, "Scout's file", listed);
    let record = (files_trait::item(path), EDDY, ours.clone());
    owned(&cx, vec![record], vec![ours]);
    editing_scout(&mut cx);
    assert_eq!(
        cx.field_text("create-changers-listed").as_deref(),
        Some("8")
    );
    cx.simulate_input("create-changers-listed", "9");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let account = |number: u64| vec![identity_role::Party::Account(number)];
    assert_eq!(
        cx.host().requests::<Submit<access_role::Contract>>(),
        [access_role::Op::SetList {
            program: files_trait::NAME.into(),
            key: path.into(),
            to: access_role::Letting::Amended {
                add: account(9),
                remove: account(ADA),
            },
        }]
    );
    let amended = Letting::Amended {
        add: vec![Party::Account(9)],
        remove: vec![Party::Account(ADA)],
    };
    assert_eq!(
        cx.host().requests::<Submit<ownership_role::Contract>>(),
        [written_by(path, amended)]
    );
}

#[test]
fn a_group_that_may_change_the_file_is_named_and_stays_in_the_list_an_edit_starts_from() {
    let path = "/home/Eddy/agents/scout.md";
    let (kitchen, ada) = (Party::Group(4), Party::Account(ADA));
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    let listed = Writers::Listed(vec![kitchen, ada.clone()]);
    let ours = a_policy(5, EDDY, "Scout's file", listed);
    let record = (files_trait::item(path), EDDY, ours.clone());
    owned(&cx, vec![record], vec![ours]);
    open(&mut cx, "agent-12");
    open(&mut cx, "agent-tab-setup");
    assert!(
        cx.has_text("Eddy, kitchen (group), Ada may change it"),
        "{:?}",
        cx.texts()
    );
    open(&mut cx, "agent-edit");
    assert_eq!(
        cx.field_text("create-changers-listed").as_deref(),
        Some("group#4, 8")
    );
    cx.simulate_input("create-changers-listed", "group#4, 9");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let amended = Letting::Amended {
        add: vec![Party::Account(9)],
        remove: vec![ada],
    };
    assert_eq!(
        cx.host().requests::<Submit<ownership_role::Contract>>(),
        [written_by(path, amended)],
        "the group neither comes nor goes"
    );
}
