//! A slot's halo terms, asked at each election with the account a request is sent as.
use super::*;

fn slot(chain: &MockChain, key: [u8; 32]) -> u64 {
    halo::mock::slot_on(chain, &key, PROGRAM).unwrap()
}

fn runs_egress_for_its_owner_alone(chain: &MockChain, key: [u8; 32]) {
    register_node(chain, key);
    has_a_row(chain);
    let does = [Capability::Http];
    let its_owner = halo::Callers::Named(vec![owner_account(chain)]);
    halo::mock::places(chain, OWNER, &key, PROGRAM, &does, its_owner);
    halo::mock::needs(chain, PROGRAM, &[Capability::Submit, Capability::Http]);
}

fn lets_in(chain: &MockChain, key: [u8; 32], account: AccountNumber) {
    halo::mock::changes_whom(chain, OWNER, slot(chain, key), &[account], &[]);
}

fn names_its_callers(chain: &MockChain, key: [u8; 32], callers: &[AccountNumber]) {
    let named = halo::Terms {
        labels: Vec::new(),
        reserved: false,
        callers: Some(callers.to_vec()),
    };
    halo::mock::ruled(chain, OWNER, slot(chain, key), named);
}

fn opens_by_the_vote(chain: &MockChain, key: [u8; 32]) {
    halo::mock::serves(chain, OWNER, &key, PROGRAM, &[]);
}

fn told(chain: &MockChain) -> String {
    let (code, why) = refused(chain);
    assert_eq!(code, code::UNAUTHORIZED, "{why}");
    why
}

#[test]
fn a_node_its_owner_keeps_answers_no_one_the_public_web_until_the_vote_opens_it() {
    let chain = chain();
    let agent = agent(&chain);
    runs_egress_for_its_owner_alone(&chain, ADA);
    assert!(serving(&chain, HTTP).is_empty());
    fetch(&chain);
    ask_as(&chain, agent, http_request(HTTP, MESSAGES, Vec::new()));
    let label = halo::node_label(&ADA);
    assert!(told(&chain).contains(&label));
    lets_in(&chain, ADA, agent);
    ask_as(&chain, agent, http_request(HTTP, MESSAGES, Vec::new()));
    assert!(told(&chain).contains("its service's Assign list"));
    assert!(assigned(&chain, ADA).is_empty());
    opens_by_the_vote(&chain, ADA);
    assert_eq!(serving(&chain, HTTP), [ADA.to_vec()]);
    fetch(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
}

#[test]
fn a_service_that_names_a_kept_node_by_key_is_answered_there_for_the_accounts_its_owner_lets_in() {
    let chain = chain();
    let agent = agent(&chain);
    runs_egress_for_its_owner_alone(&chain, ADA);
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OTHER, &register).unwrap();
    let needs = endpoint_needing(&chain, SERVICE, Vec::new());
    submit(&chain, OTHER, &needs).unwrap();
    let named = Op::Assign {
        service: SERVICE.into(),
        nodes: vec![ADA.to_vec()],
    };
    submit(&chain, OTHER, &named).unwrap();
    let message = || http_request(SERVICE, "/v1/messages", Vec::new());
    ask_as(&chain, agent, message());
    let why = told(&chain);
    assert!(
        why.contains(&format!("account {agent} is not one")),
        "{why}"
    );
    assert!(assigned(&chain, ADA).is_empty());
    lets_in(&chain, ADA, agent);
    assert_eq!(serving(&chain, SERVICE), [ADA.to_vec()]);
    ask_as(&chain, agent, message());
    ask(&chain, message());
    told(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
}

#[test]
fn a_node_whose_terms_name_its_callers_is_passed_over_for_the_rest() {
    let chain = chain();
    let agent = agent(&chain);
    runs_egress(&chain, ADA);
    runs_egress(&chain, BO);
    names_its_callers(&chain, ADA, &[agent]);
    for _ in 0..3 {
        ask(&chain, relay(b"anyone's"));
    }
    assert!(assigned(&chain, ADA).is_empty());
    assert_eq!(assigned(&chain, BO).len(), 3);
    ask_as(&chain, agent, relay(b"the agent's"));
    assert_eq!(assigned(&chain, ADA).len(), 1);
    assert_eq!(serving(&chain, RELAY), [ADA.to_vec(), BO.to_vec()]);
    names_its_callers(&chain, ADA, &[]);
    assert_eq!(serving(&chain, RELAY), [BO.to_vec()]);
    assert_eq!(
        assigned(&chain, ADA).len(),
        1,
        "a request already elected goes on"
    );
}
