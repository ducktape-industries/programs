//! Who can start an agent's conversations (`policies.rs`): the rows say
//! what ownership records, or harness's own rule while nobody claimed them, the manager claims an
//! agent's conversations nobody holds, and what the reader may start is harness's answer.
use super::*;
use ownership::Writers;

type Held = (Vec<u8>, u64, ownership::Policy);

fn a_policy(id: u64, owner: u64, name: &str, write: Writers) -> ownership::Policy {
    ownership::Policy {
        id,
        owner: ownership::Party::Account(owner),
        name: name.into(),
        write,
        retired: false,
        switched_to: None,
    }
}

fn scouts() -> Vec<u8> {
    harness::owned_key(SCOUT)
}

fn owned(cx: &TestAppContext, records: Vec<Held>, policies: Vec<ownership::Policy>) {
    cx.host()
        .handle::<Query<ownership::Ownership>>(move |query| {
            let held = |asked: &Vec<u8>| records.iter().find(|(key, ..)| key == asked);
            let named = |id: u64| {
                let held = records.iter().map(|(.., policy)| policy);
                held.chain(&policies).find(|policy| policy.id == id)
            };
            Ok(match query {
                ownership::Query::Record { key, .. } => {
                    ownership::Reply::Record(held(&key).map(|(_, owner, policy)| {
                        ownership::Record {
                            owner: ownership::Party::Account(*owner),
                            policy: policy.id,
                            kind: None,
                        }
                    }))
                }
                ownership::Query::Effective { key, .. } => {
                    ownership::Reply::Policy(held(&key).map(|(.., policy)| policy.clone()))
                }
                ownership::Query::Policies { .. } => {
                    ownership::Reply::Policies(page(policies.clone()))
                }
                ownership::Query::Defaults { .. } => ownership::Reply::Defaults(page(Vec::new())),
                ownership::Query::OnlyMe { .. } => ownership::Reply::OnlyMe(None),
                ownership::Query::Open { .. } => {
                    ownership::Reply::Open(policies.first().map(|policy| policy.id))
                }
                ownership::Query::Policy { id } => ownership::Reply::Policy(named(id).cloned()),
                ownership::Query::Admits {
                    policy: asked,
                    account,
                } => {
                    let admits = |policy: &ownership::Policy| match &policy.write {
                        ownership::Writers::Anyone => true,
                        ownership::Writers::Owner => false,
                        ownership::Writers::Listed(parties) => {
                            parties.contains(&ownership::Party::Account(account))
                        }
                    };
                    ownership::Reply::Admits(named(asked).is_some_and(admits))
                }
                ownership::Query::Linked { .. } => ownership::Reply::Linked(page(Vec::new())),
                ownership::Query::SwitchedInto { .. } => {
                    ownership::Reply::SwitchedInto(ownership::PageRows {
                        items: Vec::new(),
                        next: None,
                    })
                }
                ownership::Query::Group { id } => {
                    ownership::Reply::Group((id == 4).then(|| ownership::Group {
                        id,
                        name: "kitchen".into(),
                        manager: ownership::Party::Account(1),
                    }))
                }
                query => panic!("unexpected ownership query: {query:?}"),
            })
        });
    cx.host()
        .handle::<Submit<ownership::Ownership>>(|_| Ok(applied(Vec::new())));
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
        cx.has_text("Its manager and the network's owners"),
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
    let team = a_policy(
        5,
        EDDY,
        "Team",
        Writers::Listed(vec![ownership::Party::Account(ADA)]),
    );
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
    let listed = Writers::Listed(vec![ownership::Party::Account(ADA)]);
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    let ours = a_policy(5, EDDY, "Scout's file", listed);
    let record = (files::guard_key(path), EDDY, ours.clone());
    owned(&cx, vec![record], vec![ours]);
    editing_scout(&mut cx);
    assert_eq!(
        cx.field_text("create-changers-listed").as_deref(),
        Some("8")
    );
    cx.simulate_input("create-changers-listed", "9");
    cx.simulate_click("create-next");
    cx.run_until_parked();
    let account = |number: u64| vec![identity::Party::Account(number)];
    assert_eq!(
        cx.host().requests::<Submit<access::Access>>(),
        [access::Op::Amend {
            program: files::PROGRAM.into(),
            key: path.into(),
            add: account(9),
            remove: account(ADA),
        }]
    );
    assert_eq!(
        cx.host().requests::<Submit<ownership::Ownership>>(),
        [ownership::Op::AmendItem {
            program: files::PROGRAM.into(),
            key: files::guard_key(path),
            name: path.into(),
            add: vec![ownership::Party::Account(9)],
            remove: vec![ownership::Party::Account(ADA)],
            like: None,
        }]
    );
}

#[test]
fn a_group_that_may_change_the_file_is_named_and_stays_in_the_list_an_edit_starts_from() {
    let path = "/home/Eddy/agents/scout.md";
    let (kitchen, ada) = (ownership::Party::Group(4), ownership::Party::Account(ADA));
    let (mut cx, _) = seated(Net::default(), EDDY);
    identity_takes(&cx);
    files_take(&cx);
    let listed = Writers::Listed(vec![kitchen, ada.clone()]);
    let ours = a_policy(5, EDDY, "Scout's file", listed);
    let record = (files::guard_key(path), EDDY, ours.clone());
    owned(&cx, vec![record], vec![ours]);
    open(&mut cx, "agent-12");
    open(&mut cx, "agent-tab-setup");
    assert!(
        cx.has_text(" · Eddy, kitchen (group), Ada may change it"),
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
    assert_eq!(
        cx.host().requests::<Submit<ownership::Ownership>>(),
        [ownership::Op::AmendItem {
            program: files::PROGRAM.into(),
            key: files::guard_key(path),
            name: path.into(),
            add: vec![ownership::Party::Account(9)],
            remove: vec![ada],
            like: None,
        }],
        "the group neither comes nor goes"
    );
}
