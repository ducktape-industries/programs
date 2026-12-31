//! The programs that call each provider, as a node that runs them beside model has them in a test: the
//! chain names each with its code, and the program's own code answers.
use abi::BlobId;
use abi::role::halo::{QUERY, QUERY_HERE, QueryAsk, QueryHere};
use contract::AdapterOf;
use model_adapter_trait::{About, Query, Reply, Way, asked};
use program::{Called, Error, MockChain};

const AZURE: &str = "ducktape-industries/model-adapter-azure";
const OPENROUTER: &str = "ducktape-industries/model-adapter-openrouter";

const HERE: [(&str, &str, u8); 6] = [
    ("anthropic", model_adapter_anthropic::PROGRAM, 1),
    ("google", model_adapter_google::PROGRAM, 2),
    ("llamacpp", model_adapter_llamacpp::PROGRAM, 3),
    ("openai", model_adapter_openai::PROGRAM, 4),
    ("azure", AZURE, 5),
    ("openrouter", OPENROUTER, 6),
];

thread_local! {
    static RUNS: MockChain = seated();
}

fn seated() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<model_adapter_anthropic::ModelAdapterAnthropic>(model_adapter_anthropic::PROGRAM);
    chain.seat::<model_adapter_google::ModelAdapterGoogle>(model_adapter_google::PROGRAM);
    chain.seat::<model_adapter_llamacpp::ModelAdapterLlamacpp>(model_adapter_llamacpp::PROGRAM);
    chain.seat::<model_adapter_openai::ModelAdapterOpenai>(model_adapter_openai::PROGRAM);
    chain.seat::<model_adapter_hosted::ModelAdapterHosted>(AZURE);
    chain.seat::<model_adapter_hosted::ModelAdapterHosted>(OPENROUTER);
    chain
}

fn code(byte: u8) -> BlobId {
    BlobId::Sha256([byte; 32])
}

fn adapter_of(provider: &str) -> AdapterOf {
    match HERE.iter().find(|(word, _, _)| *word == provider) {
        Some((_, program, byte)) => AdapterOf::Runs {
            program: (*program).to_owned(),
            code: code(*byte),
        },
        None => AdapterOf::Nobody(format!("no program of this network calls {provider}")),
    }
}

/// What a node answers where it is asked who calls a provider, or is to run the one that does. None: it
/// is asked something else.
pub(crate) fn answered(call: &Called) -> Option<Result<Vec<u8>, Error>> {
    match call.target.as_str() {
        QUERY => {
            let ask: QueryAsk = abi::decode(&call.payload).unwrap();
            if ask.program != contract::PROGRAM {
                return None;
            }
            let contract::Query::AdapterOf { provider } = abi::decode(&ask.query).unwrap() else {
                panic!("a node asks model only who calls a provider");
            };
            let answer = contract::Reply::AdapterOf(adapter_of(&provider));
            Some(Ok(abi::encode(&answer)))
        }
        QUERY_HERE => {
            let ask: QueryHere = abi::decode(&call.payload).unwrap();
            let named = HERE.iter().find(|(_, program, _)| *program == ask.program);
            let (_, _, byte) = named.expect("only a program the chain named is run");
            assert_eq!(ask.code, code(*byte), "{} runs other code", ask.program);
            Some(RUNS.with(|chain| chain.query_bytes(&ask.program, &ask.query)))
        }
        _ => None,
    }
}

fn about(provider: &str) -> About {
    let AdapterOf::Runs { program, .. } = adapter_of(provider) else {
        panic!("nothing calls {provider}");
    };
    let answer = RUNS.with(|chain| chain.query_bytes(&program, &asked(&Query::About)));
    let Reply::About(about) = abi::decode(&answer.unwrap()).unwrap() else {
        panic!("{program} says nothing of itself");
    };
    about.read().expect("this build reads what it says")
}

pub(crate) fn way(provider: &str, id: &str) -> Way {
    let ways = about(provider).ways;
    let mut ways = ways.into_iter().filter_map(|way| way.read());
    let found = ways.find(|way| way.id == id);
    found.unwrap_or_else(|| panic!("{provider} has no way called {id}"))
}
