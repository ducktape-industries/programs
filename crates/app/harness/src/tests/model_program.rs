//! Whom a provider's models are asked of, by whichever name the settings call it, and what is kept of the
//! answers.
use super::accounts::{
    answer_headers, configured_as, model_read_on, replied, route_now, turn_open, turns_open,
};
use super::model_change::kept;
use super::*;
use abi::open::Later;
use abi::spread::bucket_of;
use model_adapter_trait::Adapter as _;
use model_wire::pace::Pace;
use model_wire::{Block, Usage};

const GPT: &str = "gpt-test";

/// Scout on a model of OpenAI's, which its settings name by `provider`.
fn world_on(provider: &str) -> World {
    let world = world();
    holds_account(&world.chain, openai::PROVIDER, ACCOUNT, false);
    configured_as(&world.chain, CONFIG, GPT, provider);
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
    let world = world_on(openai::PROVIDER);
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
fn a_provider_named_by_the_program_that_adapts_it_is_kept_by_its_word() {
    let world = world_on(model_adapter_openai::PROGRAM);
    let chain = &world.chain;
    let (thread, row) = asked(&world, "m1");
    says(chain, &row, "hello back");
    let its_account = (openai::PROVIDER.to_owned(), Some(ACCOUNT.to_owned()));
    assert_eq!(route_now(chain, thread), Some(its_account));
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let its_window = (openai::PROVIDER.to_owned(), GPT.to_owned());
    let window = crate::state::PROVIDER_WINDOWS.get(&ctx, &its_window);
    assert_eq!(window.unwrap(), Some(Window::Tokens(WINDOW)));
    let accounts_of = |provider: &str| {
        let provider = provider.to_owned();
        match chain.query(PROGRAM, &Query::AccountsOf { provider }) {
            Ok(Reply::AccountsOf(word)) => word,
            other => panic!("AccountsOf answers a word, not {other:?}"),
        }
    };
    let its_word = Some(openai::PROVIDER.to_owned());
    assert_eq!(accounts_of(model_adapter_openai::PROGRAM), its_word);
    assert_eq!(accounts_of(openai::PROVIDER), its_word);
    assert_eq!(accounts_of(files::PROGRAM), None);
    let name = model_adapter_openai::ModelAdapterOpenai::about().name;
    for named in [model_adapter_openai::PROGRAM, openai::PROVIDER] {
        assert_eq!(crate::model_program::called(&ctx, named), name);
    }
    assert_eq!(crate::model_program::called(&ctx, "nobody"), "nobody");
    let by_the_program = kept(chain, thread).expect("it keeps the model it opened with");
    assert_eq!(by_the_program.provider, model_adapter_openai::PROGRAM);
}

#[test]
fn naming_the_same_provider_the_other_way_asks_nothing_first() {
    let world = world_on(openai::PROVIDER);
    let chain = &world.chain;
    let (thread, row) = asked(&world, "m1");
    says(chain, &row, "hello back");
    let expected = kept(chain, thread).expect("it keeps the model it opened with");
    let destination = ModelKept {
        provider: model_adapter_openai::PROGRAM.into(),
        ..expected.clone()
    };
    changed(chain, thread, expected, destination.clone());
    assert_eq!(kept(chain, thread), Some(destination));
    assert!(turns_open(chain, thread).is_empty());
    let told = format!("model unchanged ({}/{GPT})", openai::PROVIDER);
    assert!(is_told(chain, thread, &told));
}

#[test]
fn a_change_is_told_by_the_word_of_a_provider_that_settings_name_by_its_program() {
    let world = world_on(model_adapter_openai::PROGRAM);
    let chain = &world.chain;
    let (thread, row) = asked(&world, "m1");
    says(chain, &row, "hello back");
    let expected = kept(chain, thread).expect("it keeps the model it opened with");
    assert_eq!(expected.provider, model_adapter_openai::PROGRAM);
    let destination = ModelKept {
        model: "gpt-next".into(),
        ..expected.clone()
    };
    changed(chain, thread, expected, destination);
    let word = openai::PROVIDER;
    let told = format!("model {word}/{GPT} → {word}/gpt-next");
    assert!(is_told(chain, thread, &told));
}

fn changed(chain: &MockChain, thread: u64, expected: ModelKept, destination: ModelKept) {
    let change = Op::ChangeModel {
        thread,
        expected,
        destination,
        compact: false,
    };
    chain.submit(signed(ADA), PROGRAM, &change).unwrap();
}

fn is_told(chain: &MockChain, thread: u64, words: &str) -> bool {
    let mut told = frames(chain, thread).into_iter().chain(held(chain, thread));
    told.any(|body| body.text().contains(words))
}
