//! The retired injecting request: refused whoever sends it, with nothing assigned and no secret
//! kept by its id.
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

#[test]
fn an_injecting_request_is_refused_and_assigns_nothing() {
    let chain = chain();
    serve(&chain, ADA, &[HTTP]).unwrap();
    let agent = agent(&chain);
    let request = http_request(HTTP, MESSAGES, Vec::new());
    let asked = Ask::CallInjectingAs(agent, request, github());
    chain
        .submit(Origin::Signed(STRANGER.to_vec()), ASKER, &asked)
        .unwrap();
    let refused = answers(&chain);
    assert_eq!(refused.len(), 1);
    for answer in refused {
        assert_eq!(answer.unwrap_err().code, code::INVALID_INPUT);
    }
    assert!(assigned(&chain, ADA).is_empty());
    assert!(injects(&chain, 1).is_empty());
}
