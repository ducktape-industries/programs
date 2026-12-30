//! Whom a provider's models are asked of: the program harness's params name, as the agent that asks,
//! and a call is followed where it was made whatever they name next.
use super::accounts::{
    agent_on, answer_headers, configured_as, mention_of, model_read_on, replied, turn_open,
    turns_open,
};
use super::*;
use abi::open::Later;
use abi::spread::bucket_of;
use model_wire::pace::Pace;
use model_wire::{Block, Usage};

const GPT: &str = "gpt-test";

fn named(answered_by: &[(&str, &str)]) {
    let named = answered_by.iter();
    let named = named.map(|(provider, program)| ((*provider).into(), (*program).into()));
    ANSWERED_BY.with(|kept| *kept.borrow_mut() = named.collect());
}

fn a_probe_that_answers_scout_alone() -> World {
    let mut world = world();
    world.chain.seat_awaiting::<Model>(MODEL_PROBE);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: MODEL_PROBE.into(),
    };
    let register = abi::kernel::Ask::Identity(register);
    world.chain.kernel(identity::PROGRAM, register).unwrap();
    model_placed_by_the_vote(&world.chain, MODEL_PROBE);
    let for_scout = halo::Op::PlaceFor {
        node: NODE.to_vec(),
        program: MODEL_PROBE.into(),
        callers: Some(vec![world.agent]),
    };
    let chain = &world.chain;
    chain
        .submit(signed(ADA), halo::PROGRAM, &for_scout)
        .unwrap();
    named(&[(openai::PROVIDER, MODEL_PROBE)]);
    MODELS.set(MODEL_PROBE);
    holds_account(chain, openai::PROVIDER, ACCOUNT, false);
    configured_as(chain, CONFIG, GPT, openai::PROVIDER);
    world
}

fn asked(world: &World, id: &str) -> (u64, Called) {
    let thread = world.mention(id, "hello");
    world.chain.at(2, 0);
    model_read_on(&world.chain, openai::PROVIDER, GPT, openai::PROVIDER);
    world.chain.at(3, 0);
    let (row, _) = turn_open(&world.chain, thread);
    (thread, row)
}

fn says(chain: &MockChain, row: &Called, text: &str) {
    let said = vec![Block::Text {
        text: text.into(),
        citations: Vec::new(),
    }];
    replied(chain, row, said, Usage::default(), answer_headers(ACCOUNT));
}

#[test]
fn an_answer_that_says_how_long_it_took_where_it_was_received_is_counted_there() {
    const HALO: [u8; 32] = [0xab; 32];
    let world = a_probe_that_answers_scout_alone();
    let chain = &world.chain;
    let register = halo::Op::Register { owner: world.ada };
    chain
        .submit(signed(&HALO), halo::PROGRAM, &register)
        .unwrap();
    for (key, other) in [(HALO, NODE), (NODE, HALO)] {
        let beside = halo::Op::Beside {
            key: other.to_vec(),
        };
        chain.submit(signed(&key), halo::PROGRAM, &beside).unwrap();
    }
    let (_, row) = asked(&world, "m1");
    chain.at(4, 5);
    let pace = Pace {
        first_us: 300,
        whole_us: 900,
        on: abi::hex(&HALO),
    };
    let headers = [answer_headers(ACCOUNT), vec![pace.header()]].concat();
    let said = vec![Block::Text {
        text: "there".into(),
        citations: Vec::new(),
    }];
    let usage = Usage {
        output: 40,
        ..Usage::default()
    };
    replied(chain, &row, said, usage, headers);
    let page = PageRequest::default();
    let Reply::UsagePaces(paces) = chain.query(PROGRAM, &Query::UsagePaces { page }).unwrap()
    else {
        panic!("UsagePaces answers paces");
    };
    let [of_it] = paces.items.as_slice() else {
        panic!("{:?}", paces.items);
    };
    let of_it: UsagePace = of_it.read().unwrap();
    assert_eq!(
        of_it.of,
        format!("{MODEL} {}", abi::hex(&NODE)),
        "the node beside the halo that received it is what names the computer"
    );
    let paced = Paced {
        answers: 1,
        first_us: 300,
        written_us: 600,
        ours_us: 5_000 - 900,
        output: 40,
        spread: Later(PacedSpread {
            first: [(bucket_of(300), 1)].into(),
            token: [(bucket_of(600 / 40), 40)].into(),
            ours: [(bucket_of(5_000 - 900), 1)].into(),
        }),
    };
    assert_eq!(of_it.paced, paced);
}

#[test]
fn a_provider_the_params_name_is_asked_of_that_program_as_the_agent() {
    let world = a_probe_that_answers_scout_alone();
    let chain = &world.chain;
    let (thread, row) = asked(&world, "m1");
    says(chain, &row, "from the probe");
    assert!(matches!(
        frames(chain, thread).pop(),
        Some(Body::Turn { .. })
    ));

    let other = agent_on(&world, "Other", GPT, openai::PROVIDER);
    let refused = mention_of(&world, other, "m2", "hello");
    chain.at(4, 0);
    assert!(turns_open(chain, refused).is_empty());
    let why = frames(chain, refused)
        .into_iter()
        .find_map(|body| match body {
            Body::Notice { text } => Some(text),
            _ => None,
        });
    let why = why.expect("the conversation says why it got no answer");
    assert!(
        why.contains(&format!("the calls of Other (account {other})")),
        "{why}"
    );
}

#[test]
fn a_call_is_followed_where_it_was_made_and_the_next_goes_where_the_params_say() {
    let world = a_probe_that_answers_scout_alone();
    let chain = &world.chain;
    let (thread, row) = asked(&world, "m1");
    named(&[]);
    says(chain, &row, "from the probe");
    assert!(matches!(
        frames(chain, thread).pop(),
        Some(Body::Turn { .. })
    ));
    MODELS.set(model::PROGRAM);
    holds_account(chain, openai::PROVIDER, ACCOUNT, false);
    world.mention("m2", "and now?");
    chain.at(4, 0);
    let (row, _) = turn_open(chain, thread);
    says(chain, &row, "from the pool");
    MODELS.set(MODEL_PROBE);
    assert!(called(chain).is_empty());
}

#[test]
fn closing_a_conversation_withdraws_its_call_where_it_was_made() {
    let world = a_probe_that_answers_scout_alone();
    let chain = &world.chain;
    let (thread, _) = asked(&world, "m1");
    named(&[]);
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread })
        .unwrap();
    assert!(called(chain).is_empty());
}
