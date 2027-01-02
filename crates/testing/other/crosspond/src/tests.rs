//! The crosspond role's suite on this second program.
use conformance::crosspond::Fixture;
use program::{MockChain, MockHost, Origin};

use super::*;

struct Founded;

fn votes(chain: &MockChain, op: &Op) -> Vec<u8> {
    let the_vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let exchange = Exchange::NAME.to_owned();
    chain.submit(the_vote, exchange, op).unwrap()
}

impl Fixture for Founded {
    type Program = Exchange;

    fn chain(&self, _: &[(NetworkId, &str)]) -> MockChain {
        let mut chain =
            MockChain::founded(MockHost::roles_with(abi::role::CROSSPOND, Exchange::NAME));
        let exchange = Exchange::NAME.to_owned();
        chain.seat::<Exchange>(exchange.clone());
        chain.seat::<awaits::Awaits>(MockHost::role(abi::role::AWAITS));
        chain.seat::<scheduler::Scheduler>(MockHost::role(abi::role::SCHEDULER));
        let home: NetworkId = [0x11; 32];
        chain.init(&exchange, &home).unwrap();
        chain
    }

    fn link(&self, chain: &MockChain, network: NetworkId, name: &str) -> LinkId {
        let tie = Op::Tie {
            network,
            name: name.to_owned(),
            peer: 1,
            takes: Vec::new(),
        };
        abi::decode(&votes(chain, &tie)).unwrap()
    }

    fn opens(&self, chain: &MockChain, link: LinkId, role: &str) {
        let exchange = Exchange::NAME.to_owned();
        let host = chain.host(&exchange);
        let ctx = host.exec(chain.env(exchange));
        let mut line = lines::line(&ctx, link).unwrap();
        line.takes.insert(role.to_owned());
        lines::put(&ctx, link, &line);
    }
}

#[test]
fn fills_the_crosspond_role() {
    conformance::crosspond::run(&Founded);
}

#[test]
fn answers_what_the_crosspond_role_is_asked() {
    conformance::answers::<crosspond_role::Contract, Exchange>();
}

#[test]
fn a_packet_is_answered_once() {
    let chain = Founded.chain(&[]);
    let link = Founded.link(&chain, [0x22; 32], "near");
    chain.hold(vec![7; 32], 7);
    let exchange = Exchange::NAME.to_owned();
    let sends = Op::Send {
        to: link,
        port: "mail".to_owned(),
        op: b"hello".to_vec(),
        deadline: None,
    };
    let by = Origin::Signed(vec![7; 32]);
    let sent = chain.submit(by, exchange.clone(), &sends).unwrap();
    let seq: u64 = abi::decode(&sent).unwrap();
    let result = Ok(b"hello back".to_vec());
    let answered = Op::Answered {
        link,
        seq,
        result: result.clone(),
    };
    votes(&chain, &answered);
    let asked = Query::Status { to: link, seq };
    let status: Reply = chain.query(&exchange, &asked).unwrap();
    assert_eq!(status, Reply::Status(Some(Status::Done(result))));
    let the_vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let again = chain.submit(the_vote, exchange, &answered);
    assert_eq!(again.unwrap_err().code, program::code::WRONG_STATE);
}
