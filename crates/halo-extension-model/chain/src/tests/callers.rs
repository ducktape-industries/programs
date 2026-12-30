//! Whose calls an account takes: those its computer's slot takes, as halo's terms say, whether the
//! call comes now, waits for an account or is handed on by another. One computer here was placed by its
//! owner, whose slot takes only a call that names it, and the other by the vote, whose slot has no label.
//! The list of models alone is read for whoever no computer takes.
use super::*;

struct World {
    chain: MockChain,
    named: AccountNumber,
    other: AccountNumber,
}

pub(super) fn agent(chain: &MockChain, name: &str) -> AccountNumber {
    let manager = Origin::Signed(OWNER_KEY.to_vec());
    let create = identity::Op::CreateAgent { name: name.into() };
    let made = chain.submit(manager.clone(), identity::PROGRAM, &create);
    let account = abi::decode(&made.unwrap()).unwrap();
    let script = identity::Op::SetScript {
        account,
        script: Some(identity::Script {
            calls: HARNESS.into(),
            config: format!("/{name}.md"),
        }),
    };
    chain.submit(manager, identity::PROGRAM, &script).unwrap();
    account
}

fn one_computer_answers_one_agent() -> World {
    let chain = chain();
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HARNESS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let named = agent(&chain, "named");
    let other = agent(&chain, "other");
    unplaced(&chain, NODE);
    let place = halo::Op::PlaceFor {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        callers: Some(vec![named]),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &place)
        .unwrap();
    say(&chain, OWNER_KEY, NODE, "closed");
    World {
        chain,
        named,
        other,
    }
}

pub(super) fn asks_at(chain: &MockChain, agent: AccountNumber, target: &str) {
    let op = Op::Request {
        provider: "anthropic".into(),
        prefer: None,
        head: Head {
            method: Method::Post,
            target: target.into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: Delivery::Whole,
        wait: None,
    };
    let asked = Fake::As(agent, op);
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), HARNESS, &asked)
        .unwrap();
}

impl World {
    fn asks(&self, agent: AccountNumber) {
        self.asks_at(agent, model_wire::TURN);
    }

    fn asks_at(&self, agent: AccountNumber, target: &str) {
        asks_at(&self.chain, agent, target);
    }

    fn refused(&self) -> Vec<String> {
        let answers = answers(&self.chain, HARNESS).into_iter();
        answers
            .filter_map(|answer| answer.err())
            .map(|why| format!("{}: {}", why.code, why.message))
            .collect()
    }
}

#[test]
fn an_account_takes_the_calls_its_computer_takes_and_another_takes_the_rest() {
    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, OTHER, "open");
    world.asks(world.other);
    assert_eq!(pending(&world.chain, OTHER), [(1, "open".to_owned())]);
    world.asks(world.named);
    assert_eq!(pending(&world.chain, NODE), [(2, "closed".to_owned())]);
    assert_eq!(
        order(&world.chain),
        ["closed", "open"],
        "nobody was passed over"
    );
    ask(&world.chain, HARNESS, None);
    let of_nobody = (3, "open".to_owned());
    assert_eq!(pending(&world.chain, OTHER)[1], of_nobody);
}

#[test]
fn a_call_no_computer_takes_is_refused_at_once_with_why() {
    let world = one_computer_answers_one_agent();
    world.asks(world.other);
    let why = format!(
        "unauthorized: no computer that holds an account of anthropic takes the calls of other (account {}): its owner says in Nodes, under Models, whom it answers (halo's PlaceFor)",
        world.other
    );
    assert_eq!(world.refused(), [why]);
    assert!(queued(&world.chain).is_empty());
    world.asks(world.named);
    assert_eq!(pending(&world.chain, NODE).len(), 1);
}

#[test]
fn a_computer_that_works_for_its_owner_takes_the_calls_of_an_agent_they_make_later() {
    let says = Model::ON_A_COMPUTER.unwrap();
    assert!(says.has_switch, "what has the vote let it work for owners");
    let World { chain, .. } = one_computer_answers_one_agent();
    let works = halo::Op::ForOwners {
        program: PROGRAM.into(),
        starts: Some(false),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &works).unwrap();
    let for_its_owner = halo::Op::PlaceFor {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        callers: None,
    };
    chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            halo::PROGRAM,
            &for_its_owner,
        )
        .unwrap();
    let later = agent(&chain, "later");
    let world = World {
        chain,
        named: later,
        other: later,
    };
    world.asks(later);
    assert_eq!(pending(&world.chain, NODE), [(1, "closed".to_owned())]);
}

#[test]
fn a_call_waits_for_an_account_that_takes_it_and_not_for_one_that_never_will() {
    let world = one_computer_answers_one_agent();
    add_as(&world.chain, OWNER_KEY, OTHER, "open", BASE).unwrap();
    world.asks(world.other);
    world.asks(world.other);
    assert_eq!(queued(&world.chain), [1, 2], "open is being checked");
    world.asks(world.named);
    assert_eq!(pending(&world.chain, NODE), [(3, "closed".to_owned())]);
    took(&world.chain, OTHER, "anthropic", "open", State::Ready).unwrap();
    let both = [(1, "open".to_owned()), (2, "open".to_owned())];
    assert_eq!(pending(&world.chain, OTHER), both);

    let world = one_computer_answers_one_agent();
    add_as(&world.chain, OWNER_KEY, OTHER, "open", BASE).unwrap();
    world.asks(world.other);
    remove_as(&world.chain, OWNER_KEY, "anthropic", "open").unwrap();
    assert!(queued(&world.chain).is_empty());
    assert_eq!(world.refused().len(), 1);
}

#[test]
fn a_call_given_back_goes_only_to_an_account_that_takes_it() {
    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, OTHER, "open");
    world.asks(world.named);
    world.chain.at(2, 0);
    let limited = denied(&world.chain, 1, Some(100_000));
    node_says(&world.chain, NODE, &limited).unwrap();
    assert_eq!(pending(&world.chain, OTHER), [(1, "open".to_owned())]);

    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, OTHER, "open");
    world.asks(world.other);
    world.chain.at(2, 0);
    let limited = denied(&world.chain, 1, Some(100_000));
    node_says(&world.chain, OTHER, &limited).unwrap();
    assert!(
        pending(&world.chain, NODE).is_empty(),
        "closed is not for it"
    );
    assert_eq!(world.refused().len(), 1);
}

fn under_way(world: &World) -> Vec<(u64, String, Option<AccountNumber>)> {
    let asked = Query::UnderWay {
        page: PageRequest::first(10),
    };
    let Reply::UnderWay(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("UnderWay answers UnderWay");
    };
    let calls = page.items.iter().map(|call| call.read().unwrap());
    calls
        .map(|call| (call.call, call.account.name, call.asker))
        .collect()
}

#[test]
fn a_call_is_under_way_at_the_account_that_answers_it_until_that_is_whole() {
    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, OTHER, "open");
    assert!(under_way(&world).is_empty(), "nobody asked anything");
    world.asks(world.named);
    world.asks(world.other);
    world.asks_at(world.other, model_wire::LISTED);
    let named_at = |account: &str| (1, account.to_owned(), Some(world.named));
    let other_at = (2, "open".to_owned(), Some(world.other));
    assert_eq!(under_way(&world), [named_at("closed"), other_at]);
    world.chain.at(2, 0);
    let answered = Report::Answer(Answer::Output(answered_with(200)), evidence(Use::Completed));
    let answered = on_attempt(&world.chain, 2, answered);
    node_says(&world.chain, OTHER, &answered).unwrap();
    assert_eq!(under_way(&world), [named_at("closed")]);
    let limited = denied(&world.chain, 1, Some(100_000));
    node_says(&world.chain, NODE, &limited).unwrap();
    assert_eq!(under_way(&world), [named_at("open")], "handed on");
}

#[test]
fn whoever_names_no_provider_is_given_one_whose_computer_takes_their_calls() {
    let world = one_computer_answers_one_agent();
    let choice = |asker| super::by_trait::choice(&world.chain, None, Some(asker));
    assert_eq!(choice(world.other), None);
    add_as(
        &world.chain,
        OWNER_KEY,
        OTHER,
        "open",
        "https://api.openai.com/v1",
    )
    .unwrap();
    took(&world.chain, OTHER, "openai", "open", State::Ready).unwrap();
    assert_eq!(choice(world.other).as_deref(), Some("openai"));
    assert_eq!(choice(world.named).as_deref(), Some("anthropic"));
}

#[test]
fn the_list_of_models_is_read_for_whoever_no_computer_takes_and_nothing_else_is() {
    let world = one_computer_answers_one_agent();
    world.asks_at(world.other, model_wire::LISTED);
    let listed = [(1, "closed".to_owned())];
    assert_eq!(pending(&world.chain, NODE), listed);
    let of_one_model = model_wire::model_path("opus");
    for held_to_the_terms in [
        model_wire::TURN,
        model_wire::SUMMARY,
        model_wire::SEALED_TURN,
        &of_one_model,
        "/models/",
    ] {
        world.asks_at(world.other, held_to_the_terms);
    }
    assert_eq!(world.refused().len(), 5);
    assert_eq!(pending(&world.chain, NODE), listed);

    let world = one_computer_answers_one_agent();
    remove_as(&world.chain, OWNER_KEY, "anthropic", "closed").unwrap();
    add_as(&world.chain, OWNER_KEY, NODE, "checked", BASE).unwrap();
    world.asks_at(world.other, model_wire::LISTED);
    assert_eq!(queued(&world.chain), [1], "it waits for the account");
    took(&world.chain, NODE, "anthropic", "checked", State::Ready).unwrap();
    assert_eq!(pending(&world.chain, NODE), [(1, "checked".to_owned())]);

    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, NODE, "second");
    world.asks_at(world.other, model_wire::LISTED);
    world.chain.at(2, 0);
    let limited = denied(&world.chain, 1, Some(100_000));
    node_says(&world.chain, NODE, &limited).unwrap();
    assert_eq!(pending(&world.chain, NODE), [(1, "second".to_owned())]);
}

#[test]
fn a_list_is_read_where_the_askers_other_calls_go() {
    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, OTHER, "open");
    assert_eq!(order(&world.chain), ["closed", "open"]);
    world.asks_at(world.other, model_wire::LISTED);
    assert_eq!(pending(&world.chain, OTHER), [(1, "open".to_owned())]);
    world.asks_at(world.named, model_wire::LISTED);
    assert_eq!(pending(&world.chain, NODE), [(2, "closed".to_owned())]);

    let world = one_computer_answers_one_agent();
    add_as(&world.chain, OWNER_KEY, OTHER, "open", BASE).unwrap();
    world.asks_at(world.other, model_wire::LISTED);
    assert_eq!(queued(&world.chain), [1], "open is being checked");
    took(&world.chain, OTHER, "anthropic", "open", State::Ready).unwrap();
    assert_eq!(pending(&world.chain, OTHER), [(1, "open".to_owned())]);

    let world = one_computer_answers_one_agent();
    say(&world.chain, OWNER_KEY, OTHER, "open");
    world.asks_at(world.other, model_wire::LISTED);
    world.chain.at(2, 0);
    let limited = denied(&world.chain, 1, Some(100_000));
    node_says(&world.chain, OTHER, &limited).unwrap();
    assert!(
        pending(&world.chain, NODE).is_empty(),
        "nor is it handed on"
    );
    assert_eq!(world.refused().len(), 1);
}
