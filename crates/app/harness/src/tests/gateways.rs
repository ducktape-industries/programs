//! Ask: a conversation kept outside harness asks a model through a sealed gateway, keeps each
//! sealed answer, failure included, in place of the one before, and tallies the usage it reports.
use super::*;

const GATEWAY_NAME: &str = "claude";
const SEAL_KEY: [u8; 32] = [7; 32];
const ONE_TIME_KEY: [u8; 32] = [9; 32];

fn vote() -> Origin {
    Origin::Program(::program::MockHost::role(abi::role::VALIDATORS))
}

fn set_gateway(chain: &MockChain, by: Origin) -> Result<Vec<u8>, Error> {
    let set = Op::SetGateway {
        name: GATEWAY_NAME.into(),
        service: SERVICE.into(),
        key: SEAL_KEY,
        model: "claude-opus-5-5".into(),
    };
    chain.submit(by, PROGRAM, &set)
}

fn kept_outside(chain: &MockChain, agent: AccountNumber, key: &[u8]) -> u64 {
    let open = Op::OpenExternal {
        agent,
        place: String::new(),
        topic: String::new(),
    };
    abi::decode(&chain.submit(signed(key), PROGRAM, &open).unwrap()).unwrap()
}

fn sealed_answer(chain: &MockChain, thread: u64) -> Option<SealedAnswer> {
    let asked = Query::SealedAnswer { thread };
    let Reply::SealedAnswer(answer) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("a sealed answer answers as one")
    };
    answer
}

fn ask_with(
    chain: &MockChain,
    thread: u64,
    key: &[u8],
    sealed: Vec<u8>,
    height: u64,
) -> Result<Vec<u8>, Error> {
    chain.at(height, 0);
    let ask = Op::Ask {
        thread,
        gateway: GATEWAY_NAME.into(),
        sealed,
    };
    chain.submit(signed(key), PROGRAM, &ask)
}

fn ask(chain: &MockChain, thread: u64, key: &[u8], height: u64) -> Result<Vec<u8>, Error> {
    let sealed = [ONE_TIME_KEY.as_slice(), b"a turn sealed to the gateway"].concat();
    ask_with(chain, thread, key, sealed, height)
}

fn gateway_answers(chain: &MockChain, body: &[u8], height: u64) {
    let [request]: [RequestRow; 1] = assigned(chain, SERVICE).try_into().unwrap();
    let Request::Http { head, .. } = request.request.clone() else {
        panic!("a gateway ask is an HTTP request")
    };
    chain.at(height, 0);
    let asked = (head.method, path(&head));
    assert_eq!(asked, (http::Method::Post, model_wire::SEALED_TURN));
    let usage = json!({ "input": 10, "output": 5, "cache_read": 0, "cache_write": 0 });
    let response = http::Response {
        status: 200,
        headers: vec![(model_wire::USAGE_HEADER.into(), usage.to_string())],
        body: body.to_vec(),
    };
    answer_raw(chain, &request, Answer::Output(abi::encode(&response)));
}

#[test]
fn each_sealed_answer_names_its_turn_replaces_the_one_before_and_tallies_its_usage() {
    let world = world();
    let chain = &world.chain;
    set_gateway(chain, vote()).unwrap();
    let thread = kept_outside(chain, world.ada, ADA);
    assert_eq!(sealed_answer(chain, thread), None);
    let short = ask_with(chain, thread, ADA, b"no one-time key".to_vec(), 1).unwrap_err();
    assert_eq!(short.code, code::INVALID_INPUT);
    let asks = [(0, 2, b"first".as_slice()), (1, 4, b"second".as_slice())];
    for (ask_number, asked_at, body) in asks {
        ask(chain, thread, ADA, asked_at).unwrap();
        gateway_answers(chain, body, asked_at + 1);
        let kept = SealedAnswer {
            ask: ask_number,
            turn: ONE_TIME_KEY,
            status: 200,
            body: body.to_vec(),
        };
        assert_eq!(sealed_answer(chain, thread), Some(kept));
    }
    let Reply::Tally(tally) = chain.query(PROGRAM, &Query::Tally { thread }).unwrap() else {
        panic!("a tally answers as one")
    };
    assert_eq!((tally.usage.input, tally.usage.output), (20, 10));
}

#[test]
fn an_ask_the_gateway_never_answers_is_kept_as_a_failed_answer_to_its_turn() {
    let world = world();
    let chain = &world.chain;
    set_gateway(chain, vote()).unwrap();
    let thread = kept_outside(chain, world.ada, ADA);
    ask(chain, thread, ADA, 2).unwrap();
    let [request]: [RequestRow; 1] = assigned(chain, SERVICE).try_into().unwrap();
    chain.at(3, 0);
    answer_raw(
        chain,
        &request,
        Answer::Failed("the gateway is down".into()),
    );
    let answer = sealed_answer(chain, thread).expect("an unanswered ask keeps an answer");
    assert_eq!(
        (answer.ask, answer.turn, answer.status),
        (0, ONE_TIME_KEY, 502)
    );
    let said = String::from_utf8(answer.body).unwrap();
    assert!(said.contains("the gateway is down"), "{said}");
}

#[test]
fn only_the_vote_or_the_holder_of_harnesss_name_names_a_gateway() {
    let world = world();
    let chain = &world.chain;
    assert!(
        set_gateway(chain, signed(ADA)).is_err(),
        "an account that holds no name names no gateway"
    );
    set_gateway(chain, vote()).unwrap();
    let asked = Query::Gateway {
        name: GATEWAY_NAME.into(),
    };
    let Reply::Gateway(Some(row)) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("the gateway is named");
    };
    assert_eq!((row.key, row.model.as_str()), (SEAL_KEY, "claude-opus-5-5"));
}

#[test]
fn a_kept_gateway_service_asks_nothing_for_an_asker_its_owner_has_not_named() {
    let world = world();
    let chain = &world.chain;
    set_gateway(chain, vote()).unwrap();
    let kept = Op::ServeManaged {
        service: SERVICE.into(),
        managed_only: true,
    };
    chain.submit(signed(ADA), PROGRAM, &kept).unwrap();
    let bos = kept_outside(chain, world.bo, BO);
    let refused = ask(chain, bos, BO, 2).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(sealed_answer(chain, bos), None);
    let adas = kept_outside(chain, world.ada, ADA);
    ask(chain, adas, ADA, 3).unwrap();
}

#[test]
fn closing_the_conversation_lets_its_sealed_answer_go() {
    let world = world();
    let chain = &world.chain;
    set_gateway(chain, vote()).unwrap();
    let thread = kept_outside(chain, world.ada, ADA);
    ask(chain, thread, ADA, 2).unwrap();
    gateway_answers(chain, b"answer", 3);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert_eq!(sealed_answer(chain, thread), None);
    assert!(ask(chain, thread, ADA, 4).is_err());
}

#[test]
fn an_answered_ask_lets_its_sealed_turn_go() {
    let world = world();
    let chain = &world.chain;
    set_gateway(chain, vote()).unwrap();
    let thread = kept_outside(chain, world.ada, ADA);
    ask(chain, thread, ADA, 2).unwrap();
    let [request]: [RequestRow; 1] = assigned(chain, SERVICE).try_into().unwrap();
    let Request::Http { body, .. } = &request.request else {
        panic!("a gateway is asked over http");
    };
    let [part] = body.as_slice() else {
        panic!("one sealed part");
    };
    let part = *part;
    assert!(
        harness_holds(chain, part),
        "the sealed turn is held while egress sends it"
    );
    gateway_answers(chain, b"answer", 3);
    assert!(!harness_holds(chain, part), "an answered turn is let go");
}

fn harness_holds(chain: &MockChain, part: BlobId) -> bool {
    let host = chain.host(PROGRAM).borrow();
    let alone = host
        .holders
        .get(&part)
        .is_some_and(|holders| holders.contains(PROGRAM));
    let on_a_line = host.lines.values().any(|held| *held == part);
    alone || on_a_line
}

fn sealed_part(request: &RequestRow) -> BlobId {
    let Request::Http { body, .. } = &request.request else {
        panic!("a gateway is asked over http");
    };
    let [part] = body.as_slice() else {
        panic!("one sealed part");
    };
    *part
}

#[test]
fn an_ask_still_waiting_keeps_its_sealed_turn_while_another_is_answered() {
    let world = world();
    let chain = &world.chain;
    set_gateway(chain, vote()).unwrap();
    let thread = kept_outside(chain, world.ada, ADA);
    let first = [[1u8; 32].as_slice(), b"first turn"].concat();
    let second = [[2u8; 32].as_slice(), b"second turn"].concat();
    ask_with(chain, thread, ADA, first, 2).unwrap();
    ask_with(chain, thread, ADA, second, 3).unwrap();
    let open = assigned(chain, SERVICE);
    let [answered_first, still_waiting] = open.as_slice() else {
        panic!("both asks wait on egress");
    };
    let (answered_part, waiting_part) = (sealed_part(answered_first), sealed_part(still_waiting));
    assert_ne!(answered_part, waiting_part);
    let response = |body: &[u8]| http::Response {
        status: 200,
        headers: Vec::new(),
        body: body.to_vec(),
    };
    chain.at(4, 0);
    answer_raw(
        chain,
        &answered_first,
        Answer::Output(abi::encode(&response(b"one"))),
    );
    assert!(
        !harness_holds(chain, answered_part),
        "the answered turn is let go"
    );
    assert!(
        harness_holds(chain, waiting_part),
        "the waiting turn is held while egress still sends it"
    );
    chain.at(5, 0);
    answer_raw(
        chain,
        &still_waiting,
        Answer::Output(abi::encode(&response(b"two"))),
    );
    assert!(!harness_holds(chain, waiting_part), "then it is let go too");
}
