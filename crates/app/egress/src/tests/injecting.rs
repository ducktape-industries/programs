//! An injecting request: an HTTP request an account sends, kept by its id with the secrets its
//! headers take until it closes, and its destination spelled one way for the app and the node.
use super::*;

fn agent(chain: &MockChain) -> AccountNumber {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: ASKER.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let owner = Origin::Signed(OWNER.to_vec());
    let create = identity::Op::CreateAgent {
        name: "Scout".into(),
    };
    let made = chain
        .submit(owner.clone(), identity::PROGRAM, &create)
        .unwrap();
    let agent: AccountNumber = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: ASKER.into(),
            config: "/scout.md".into(),
        }),
    };
    chain.submit(owner, identity::PROGRAM, &script).unwrap();
    agent
}

fn github() -> Vec<Inject> {
    vec![Inject {
        header: "authorization".into(),
        secret: "@ducktape-industries/secrets/secret/15/github".into(),
    }]
}

fn injects(chain: &MockChain, id: u64) -> Vec<Inject> {
    let Reply::Injects(found) = chain.query(PROGRAM, &Query::Injects { id }).unwrap() else {
        panic!()
    };
    found
}

fn inject_as(chain: &MockChain, account: AccountNumber, request: Request, inject: Vec<Inject>) {
    let asked = Ask::CallInjectingAs(account, request, inject);
    chain
        .submit(Origin::Signed(STRANGER.to_vec()), ASKER, &asked)
        .unwrap();
}

#[test]
fn an_injecting_request_keeps_its_secrets_until_it_is_answered() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP]).unwrap();
    let agent = agent(&chain);
    inject_as(
        &chain,
        agent,
        http_request(HTTP, MESSAGES, Vec::new()),
        github(),
    );
    assert_eq!(injects(&chain, 1), github());
    assert_eq!(sender(&chain, 1), Some(agent));
    chain.at(2, 0);
    answer(&chain, ADA, 1, Answer::Output(b"done".to_vec())).unwrap();
    assert!(injects(&chain, 1).is_empty());
    assert!(request_row(&chain, 1).is_none());
}

#[test]
fn an_expired_injecting_request_drops_its_secrets() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP]).unwrap();
    let agent = agent(&chain);
    inject_as(
        &chain,
        agent,
        http_request(HTTP, MESSAGES, Vec::new()),
        github(),
    );
    assert_eq!(injects(&chain, 1), github());
    chain.at(2 + DEFAULT_WAIT, 0);
    assert!(request_row(&chain, 1).is_none());
    assert!(injects(&chain, 1).is_empty());
}

#[test]
fn only_an_http_request_an_account_sends_takes_secrets() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP, RELAY]).unwrap();
    let agent = agent(&chain);
    inject_as(&chain, agent, relay(b"ping"), github());
    inject_as(
        &chain,
        agent,
        http_request(HTTP, MESSAGES, Vec::new()),
        Vec::new(),
    );
    let refused = answers(&chain);
    assert_eq!(refused.len(), 2);
    for answer in refused {
        assert_eq!(answer.unwrap_err().code, code::INVALID_INPUT);
    }
    assert!(assigned(&chain, ADA).is_empty());
}

#[test]
fn a_destination_is_an_origin_for_http_and_a_pinned_path_for_a_service() {
    let (dest, pin) = destination(HTTP, "https://API.github.com/user?x=1", None).unwrap();
    assert_eq!((dest.as_str(), pin), ("https://api.github.com", None));
    assert_eq!(destination(HTTP, "/relative", None), None);
    let endpoint = Endpoint {
        code: BlobId::Sha256([7; 32]),
        needs: Vec::new(),
        base: Some("https://pods.example".into()),
    };
    let (dest, pin) = destination("pods", "/v1/pods", Some(&endpoint)).unwrap();
    assert_eq!(dest, "egress/service/pods");
    assert!(pin.is_some());
    let moved = Endpoint {
        base: Some("https://elsewhere.example".into()),
        ..endpoint.clone()
    };
    assert_ne!(
        destination("pods", "/v1/pods", Some(&moved)).unwrap().1,
        pin
    );
    assert_eq!(
        destination("pods", "/v2/other", Some(&endpoint)).unwrap().1,
        pin
    );
}
