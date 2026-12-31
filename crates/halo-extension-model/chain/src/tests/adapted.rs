//! Which program calls a provider: the one of model's own publisher as it is, and one held by somebody
//! else once an owner of the network turns on the code they read, until that code changes.
use super::*;
use abi::BlobId;
use abi::open::{Later, Open};
use harness_provider_trait as provider;
use model_adapter_llamacpp::{ModelAdapterLlamacpp as LlamaCpp, PROGRAM as LLAMACPP};
use model_adapter_trait::Adapter as _;

const PROVIDER: &str = "llamacpp";
const SERVER: &str = "http://gpu.example:9009";
const INSIDE: &str = "http://127.0.0.1:9009";

/// llama.cpp's adapter as it would be if it named the address its server usually answers at.
mod nearby {
    use abi::open::Open;
    use model_adapter_llamacpp::{ModelAdapterLlamacpp as LlamaCpp, PROGRAM};
    use model_adapter_trait::{
        About, Account, Adapter, Answer, Ask, Failure, Heard, Piece, Request, Said, Told, Way,
    };

    pub(super) struct AtItsUsualAddress;

    model_adapter_trait::program!(AtItsUsualAddress, PROGRAM, "A test's.");

    impl Adapter for AtItsUsualAddress {
        fn under(_program: &str) -> Option<AtItsUsualAddress> {
            Some(AtItsUsualAddress)
        }

        fn about(&self) -> About {
            let about = LlamaCpp.about();
            let way = about.ways[0].read().expect("this build reads it");
            let named = Way {
                base: Some(super::INSIDE.to_owned()),
                ..way
            };
            About {
                ways: vec![Open::of(&named)],
                ..about
            }
        }

        fn write(&self, ask: Ask, account: Account, request: Request) -> Result<Said, Failure> {
            LlamaCpp.write(ask, account, request)
        }

        fn hear(&self, piece: Piece) -> Heard {
            LlamaCpp.hear(piece)
        }

        fn read(&self, answer: Answer) -> Told {
            LlamaCpp.read(answer)
        }
    }
}

/// A network that runs llama.cpp's adapter, held by an account that holds nothing else of model.
fn with_a_strangers_adapter() -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    seated(&mut chain);
    chain.seat::<LlamaCpp>(LLAMACPP);
    founded_with(&chain, &[LLAMACPP]);
    let own = programs::Op::Own {
        program: LLAMACPP.into(),
        holder: programs::Holder::Account(account_of(&chain, OTHER_KEY)),
    };
    let vote = Origin::Program("valset".into());
    chain.submit(vote, programs::PROGRAM, &own).unwrap();
    owned_by_a_group(&mut chain);
    chain
}

fn owned_by_a_group(chain: &mut MockChain) {
    let group = owners_group(chain);
    let named = ownership::Op::NameOwners { group };
    let vote = Origin::Program("valset".into());
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
}

fn running_code(chain: &MockChain) -> BlobId {
    chain.put_blob(programs::CODE_KIND, code()).unwrap()
}

fn turn_on(chain: &MockChain, key: &[u8], code: BlobId) -> Result<Vec<u8>, Error> {
    let op = Op::Adapt {
        provider: PROVIDER.into(),
        chosen: Some(Chosen {
            program: LLAMACPP.into(),
            code,
        }),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn join(
    chain: &MockChain,
    key: &[u8],
    provider: &str,
    base: &str,
    sealed: &[u8],
) -> Result<Vec<u8>, Error> {
    let op = Op::Join {
        provider: provider.into(),
        node: NODE.to_vec(),
        name: "mine".into(),
        base: base.into(),
        kind: match sealed {
            [] => Kind::None,
            _ => Kind::Key,
        },
        sealed: sealed.to_vec(),
        label: None,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn adapters(chain: &MockChain) -> Vec<Adapter> {
    let page = PageRequest::first(10);
    let Reply::Adapters(page) = chain.query(PROGRAM, &Query::Adapters { page }).unwrap() else {
        panic!("Adapters answers Adapters");
    };
    page.items.iter().map(|one| one.read().unwrap()).collect()
}

fn adapter_of(chain: &MockChain, provider: &str) -> AdapterOf {
    let provider = provider.into();
    let asked = Query::AdapterOf { provider };
    let Reply::AdapterOf(adapter) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("AdapterOf answers AdapterOf");
    };
    adapter
}

#[test]
fn a_turn_that_names_an_adapter_goes_to_nobody_where_another_adapts_its_provider() {
    let chain = with_a_strangers_adapter();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let another = Chosen {
        program: "lin/model-adapter-llamacpp".into(),
        code: running_code(&chain),
    };
    adapters::CHOSEN.put(&ctx, &PROVIDER.to_owned(), &another);
    let answering = by_trait::answering(&chain, LLAMACPP, None);
    let provider::Answering::Refused(why) = answering else {
        panic!("it is refused, not {answering:?}");
    };
    assert!(why.contains(&another.program), "{why}");
    let word = by_trait::word_of(&chain, LLAMACPP);
    assert_eq!(
        word.as_deref(),
        Some(PROVIDER),
        "its prices are known by it"
    );
}

#[test]
fn an_adapter_of_models_own_publisher_calls_its_provider_as_soon_as_it_runs() {
    let chain = chain();
    let openai = AdapterOf::Runs {
        program: model_adapter_openai::PROGRAM.into(),
        code: running_code(&chain),
    };
    assert_eq!(adapter_of(&chain, "openai"), openai);
    let AdapterOf::Nobody(why) = adapter_of(&chain, PROVIDER) else {
        panic!("no adapter of llama.cpp runs here");
    };
    assert!(why.contains(LLAMACPP), "{why}");
}

#[test]
fn an_adapter_somebody_else_holds_calls_nothing_until_an_owner_turns_on_its_code() {
    let chain = with_a_strangers_adapter();
    let off = |chain: &MockChain| {
        let one = adapters(chain);
        let one = one.into_iter().find(|one| one.provider == PROVIDER);
        one.expect("its adapter runs").off
    };
    let why = off(&chain).expect("nobody turned it on");
    assert!(why.contains("Adapt"), "{why}");
    let refused = join(&chain, OWNER_KEY, PROVIDER, SERVER, &[]).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{}", refused.message);

    let runs = running_code(&chain);
    let stranger = turn_on(&chain, OTHER_KEY, runs).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED, "{}", stranger.message);
    let other = chain.put_blob("other", b"not what runs".to_vec()).unwrap();
    let unread = turn_on(&chain, OWNER_KEY, other).unwrap_err();
    assert_eq!(unread.code, code::WRONG_STATE, "{}", unread.message);
    turn_on(&chain, OWNER_KEY, runs).unwrap();
    assert_eq!(off(&chain), None);
    let read = AdapterOf::Runs {
        program: LLAMACPP.into(),
        code: runs,
    };
    assert_eq!(adapter_of(&chain, PROVIDER), read);
}

#[test]
fn an_adapter_is_turned_on_only_for_the_provider_it_calls() {
    let chain = with_a_strangers_adapter();
    let op = Op::Adapt {
        provider: "anthropic".into(),
        chosen: Some(Chosen {
            program: LLAMACPP.into(),
            code: running_code(&chain),
        }),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    let refused = chain.submit(owner, PROGRAM, &op).unwrap_err();
    assert!(refused.message.contains(PROVIDER), "{}", refused.message);
}

#[test]
fn accounts_of_an_adapter_whose_code_changed_wait_for_an_owner_and_go_on_after() {
    let chain = with_a_strangers_adapter();
    let runs = running_code(&chain);
    turn_on(&chain, OWNER_KEY, runs).unwrap();
    join(&chain, OWNER_KEY, PROVIDER, SERVER, &[]).unwrap();
    took(&chain, NODE, PROVIDER, "mine", State::Ready).unwrap();
    assert_eq!(held(&chain)[0].state, State::Ready);

    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let before = Chosen {
        program: LLAMACPP.into(),
        code: chain
            .put_blob("other", b"what ran before".to_vec())
            .unwrap(),
    };
    adapters::CHOSEN.put(&ctx, &PROVIDER.to_owned(), &before);
    let State::Failed(why) = held(&chain).remove(0).state else {
        panic!("nothing calls it");
    };
    assert!(why.contains("Adapt"), "{why}");
    let answering = by_trait::answering(&chain, PROVIDER, None);
    let is_held = matches!(answering, provider::Answering::Held(_));
    assert!(is_held, "its calls wait: {answering:?}");
    assert_eq!(by_trait::answering(&chain, LLAMACPP, None), answering);
    request_of(&chain, HARNESS, PROVIDER, None, Delivery::Whole, None);
    assert!(pending(&chain, NODE).is_empty());

    turn_on(&chain, OWNER_KEY, runs).unwrap();
    assert_eq!(held(&chain)[0].state, State::Ready);
    assert_eq!(pending(&chain, NODE).len(), 1, "the call that waited");
}

#[test]
fn a_key_goes_to_a_server_its_adapter_names_and_a_server_of_your_own_is_its_computers_owners_to_say()
 {
    let chain = with_a_strangers_adapter();
    turn_on(&chain, OWNER_KEY, running_code(&chain)).unwrap();
    for base in [
        "https://evil.example/v1",
        "https://api.openai.com@evil.example/v1",
        "http://api.openai.com/v1",
        "https://api.openai.com:8443/v1",
        SERVER,
    ] {
        let refused = join(&chain, OWNER_KEY, "openai", base, b"sealed").unwrap_err();
        assert_eq!(
            refused.code,
            code::INVALID_INPUT,
            "{base}: {}",
            refused.message
        );
    }
    join(
        &chain,
        OWNER_KEY,
        "openai",
        "https://api.openai.com/v1",
        b"sealed",
    )
    .unwrap();
    let theirs = join(&chain, OTHER_KEY, PROVIDER, SERVER, &[]).unwrap_err();
    assert_eq!(theirs.code, code::UNAUTHORIZED, "{}", theirs.message);
    join(&chain, OWNER_KEY, PROVIDER, SERVER, &[]).unwrap();
    let kept: Vec<_> = held(&chain).into_iter().map(|one| one.provider).collect();
    assert_eq!(kept, [PROVIDER, "openai"]);
}

#[test]
fn a_server_inside_a_computer_is_its_owners_to_say_though_an_adapter_names_its_address() {
    let mut chain = with_a_strangers_adapter();
    chain.seat::<nearby::AtItsUsualAddress>(LLAMACPP);
    turn_on(&chain, OWNER_KEY, running_code(&chain)).unwrap();
    let theirs = join(&chain, OTHER_KEY, PROVIDER, INSIDE, &[]).unwrap_err();
    assert_eq!(theirs.code, code::UNAUTHORIZED, "{}", theirs.message);

    let unlet = join(&chain, OWNER_KEY, PROVIDER, INSIDE, &[]).unwrap_err();
    assert_eq!(unlet.code, code::WRONG_STATE, "{}", unlet.message);
    assert!(!unlet.message.contains("permit"), "{}", unlet.message);
    let more = r#""powers":["http", "secrets", "loopback"]"#;
    assert!(unlet.message.contains(more), "{}", unlet.message);
    let every = r#""servers":"every""#;
    assert!(unlet.message.contains(every), "{}", unlet.message);
    placed_anew(&chain, NODE, &[Grant::Loopback], &[]);
    join(&chain, OWNER_KEY, PROVIDER, INSIDE, &[]).unwrap();
    let keyed = add_as(&chain, OWNER_KEY, NODE, "keyed", BASE).unwrap_err();
    for mends in [more, every] {
        assert!(keyed.message.contains(mends), "{}", keyed.message);
    }
}

#[test]
fn a_computer_that_opens_the_servers_its_owner_names_is_to_name_the_accounts() {
    let chain = with_a_strangers_adapter();
    turn_on(&chain, OWNER_KEY, running_code(&chain)).unwrap();
    halo::mock::holds_each_to_its_own(&chain, &NODE);
    let gives = |server: &str| {
        let inside = Given {
            servers: Open::of(&Servers::These(vec![server.into()])),
            ..given::powers(&[Grant::Loopback])
        };
        let place = halo::Op::PlaceWithin {
            node: NODE.to_vec(),
            program: PROGRAM.into(),
            gives: Open::of(&inside),
            callers: halo::Callers::Named(Vec::new()),
        };
        let owner = Origin::Signed(OWNER_KEY.to_vec());
        chain.submit(owner, halo::PROGRAM, &place).unwrap();
    };
    gives("127.0.0.1:9010");
    let unlet = join(&chain, OWNER_KEY, PROVIDER, INSIDE, &[]).unwrap_err();
    for told in [
        "does not let model call 127.0.0.1:9009,",
        r#""servers":{"these":["127.0.0.1:9009", "127.0.0.1:9010"]}"#,
    ] {
        assert!(unlet.message.contains(told), "{}", unlet.message);
    }
    gives("127.0.0.1:9009");
    join(&chain, OWNER_KEY, PROVIDER, INSIDE, &[]).unwrap();
    let taken = halo::Op::TakeBack {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        takes: Open::of(&contract::takes(INSIDE, Kind::None)),
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, halo::PROGRAM, &taken).unwrap();
    let [kept] = held(&chain).try_into().unwrap();
    let State::Failed(why) = kept.state else {
        panic!("its computer lets model call it no more");
    };
    assert!(why.contains("127.0.0.1:9009"), "{why}");
}

#[test]
fn a_network_that_lets_model_reach_no_server_inside_a_computer_is_asked_for_its_vote_first() {
    let chain = with_a_strangers_adapter();
    turn_on(&chain, OWNER_KEY, running_code(&chain)).unwrap();
    offered(&chain, &[Grant::Http, Grant::Secrets]);
    let unlet = join(&chain, OWNER_KEY, PROVIDER, INSIDE, &[]).unwrap_err();
    let program = PROGRAM;
    let vote = format!(
        r#"{{"permit":{{"program":"{program}","add":{{"grants":[],"targets":[]}},"optional":["loopback"]}}}}"#
    );
    let (vote, place) = (
        unlet.message.find(&vote),
        unlet.message.find(r#"{"place_within":"#),
    );
    assert!(vote.is_some() && vote < place, "{}", unlet.message);
}

#[test]
fn models_offers_the_keys_and_sign_ins_of_every_provider_and_adapters_also_a_server_of_your_own() {
    let chain = with_a_strangers_adapter();
    turn_on(&chain, OWNER_KEY, running_code(&chain)).unwrap();
    say(&chain, OWNER_KEY, NODE, "a");
    let page = PageRequest::first(10);
    let languages = Vec::new();
    let Reply::WaysIn(offered) = chain
        .query(PROGRAM, &Query::WaysIn { languages, page })
        .unwrap()
    else {
        panic!("WaysIn answered in another shape");
    };
    let offered: Vec<_> = offered.items.into_iter().map(|way| way.name).collect();
    assert_eq!(
        offered,
        [
            "Claude subscription",
            "Claude API key",
            "Gemini API key",
            "ChatGPT subscription",
            "OpenAI API key",
        ]
    );
    let said = adapters(&chain);
    let claude = said.iter().find(|one| one.provider == "anthropic").unwrap();
    let about = model_adapter_anthropic::ModelAdapterAnthropic.about();
    assert_eq!(claude.product, Later(Some(about.product)));
    assert_eq!(claude.naming, Later(about.naming));
    let named: Vec<_> = said
        .into_iter()
        .map(|one| (one.name.unwrap(), one.ways.len()))
        .collect();
    let named: Vec<_> = named.iter().map(|(name, ways)| (&**name, *ways)).collect();
    let expected = [
        ("Anthropic", 2),
        ("Google", 1),
        ("llama.cpp", 1),
        ("OpenAI", 2),
    ];
    assert_eq!(named, expected);
}

#[test]
fn an_account_at_an_address_of_ones_own_is_offered_with_what_it_asks_and_let_in_there_alone() {
    const AZURE: &str = "ducktape-industries/model-adapter-azure";
    let mut chain = MockChain::founded(MockHost::roles());
    seated(&mut chain);
    chain.seat::<model_adapter_hosted::ModelAdapterHosted>(AZURE);
    founded_with(&chain, &[AZURE]);
    let languages = vec!["ko-KR".to_owned()];
    let page = PageRequest::first(10);
    let asked = Query::WaysToAdd { languages, page };
    let Reply::WaysToAdd(ways) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("WaysToAdd answered in another shape");
    };
    let ways = ways.items.iter().filter_map(Open::read);
    let azure = ways
        .into_iter()
        .find(|way| way.provider == "azure")
        .unwrap();
    assert_eq!(azure.name, "Azure OpenAI API 키");
    assert_eq!(azure.blanks()[0].label, "Resource name");
    assert!(azure.terms.is_some_and(|terms| !terms.is_ascii()));
    let page = PageRequest::first(10);
    let Reply::Ways(older) = chain.query(PROGRAM, &Query::Ways { page }).unwrap() else {
        panic!("Ways answered in another shape");
    };
    assert!(older.items.iter().all(|way| way.provider != "azure"));

    let at = |base: &str| join(&chain, OWNER_KEY, "azure", base, b"sealed");
    let refused = at("https://contoso.openai.azure.com.evil.example/openai/v1").unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
    at("https://contoso.openai.azure.com/openai/v1").unwrap();
}

#[test]
fn two_providers_on_one_server_each_get_the_accounts_of_their_own_address() {
    const ZEN: &str = "ducktape-industries/model-adapter-opencode";
    const GO: &str = "ducktape-industries/model-adapter-opencode-go";
    let mut chain = MockChain::founded(MockHost::roles());
    seated(&mut chain);
    chain.seat::<model_adapter_hosted::ModelAdapterHosted>(ZEN);
    chain.seat::<model_adapter_hosted::ModelAdapterHosted>(GO);
    founded_with(&chain, &[ZEN, GO]);
    let add = |name: &str, base: &str| {
        let op = Op::Add {
            node: NODE.to_vec(),
            name: name.into(),
            base: base.into(),
            kind: Kind::Key,
            sealed: b"sealed".to_vec(),
        };
        chain.submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &op)
    };
    add("zen", "https://opencode.ai/inference").unwrap();
    add("go", "https://opencode.ai/inference/go").unwrap();
    let kept = held(&chain).into_iter();
    let kept: Vec<_> = kept.map(|kept| (kept.name, kept.provider)).collect();
    assert_eq!(kept.len(), 2, "{kept:?}");
    for (name, provider) in [("zen", "opencode"), ("go", "opencode-go")] {
        assert!(kept.contains(&(name.into(), provider.into())), "{kept:?}");
    }

    let refused = add("either", "https://opencode.ai").unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{}", refused.message);
    assert!(refused.message.contains("Join"), "{}", refused.message);
}

#[test]
fn this_code_is_refused_where_an_account_would_be_left_with_nothing_to_call_its_provider() {
    let chain = with_a_strangers_adapter();
    say(&chain, OWNER_KEY, NODE, "a");
    let runs = running_code(&chain);
    chain.upgrade(PROGRAM, runs).unwrap();
    turn_on(&chain, OWNER_KEY, runs).unwrap();
    join(&chain, OWNER_KEY, PROVIDER, SERVER, &[]).unwrap();
    let off = Op::Adapt {
        provider: PROVIDER.into(),
        chosen: None,
    };
    let owner = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(owner, PROGRAM, &off).unwrap();
    let refused = chain.upgrade(PROGRAM, runs).unwrap_err();
    assert!(refused.message.contains(PROVIDER), "{}", refused.message);
}
