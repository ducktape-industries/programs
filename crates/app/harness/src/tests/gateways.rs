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
    let (request, head) = open_request(chain);
    chain.at(height, 0);
    let asked = (head.method, path(&head));
    assert_eq!(asked, (http::Method::Post, model_wire::SEALED_TURN));
    let usage = json!({ "input": 10, "output": 5, "cache_read": 0, "cache_write": 0 });
    let response = http::Response {
        status: 200,
        headers: vec![(model_wire::USAGE_HEADER.into(), usage.to_string())],
        body: body.to_vec(),
    };
    answer_raw(chain, request.id, Answer::Output(abi::encode(&response)));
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
    let (request, _) = open_request(chain);
    chain.at(3, 0);
    answer_raw(
        chain,
        request.id,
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
