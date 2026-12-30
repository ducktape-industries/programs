//! Whose calls an account takes: those its computer's slot takes, as halo's terms say, whether the
//! call comes now, waits for an account or is handed on by another. One computer here was placed by its
//! owner, whose slot takes only a call that names it, and the other by the vote, whose slot has no label.
//! The list of models alone is read for whoever no computer takes. What an agent is told before it asks
//! is what becomes of its call, which every call asked here is held to.
use super::by_trait::{answering, answering_to};
use super::owners_alone::this_code_lands;
use super::*;

struct World {
    chain: MockChain,
    named: AccountNumber,
    other: AccountNumber,
}

pub(super) fn agent(chain: &MockChain, name: &str) -> AccountNumber {
    agent_of(chain, OWNER_KEY, name)
}

fn agent_of(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let manager = Origin::Signed(key.to_vec());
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

fn where_agents_are_made() -> MockChain {
    let chain = chain();
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HARNESS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    chain
}

fn placed_for(chain: &MockChain, key: &[u8], node: [u8; 32], callers: Option<&[AccountNumber]>) {
    let place = halo::Op::PlaceFor {
        node: node.to_vec(),
        program: PROGRAM.into(),
        callers: callers.map(<[_]>::to_vec),
    };
    chain
        .submit(Origin::Signed(key.to_vec()), halo::PROGRAM, &place)
        .unwrap();
}

fn one_computer_answers_one_agent() -> World {
    let chain = where_agents_are_made();
    this_code_lands(&chain);
    let named = agent(&chain, "named");
    let other = agent(&chain, "other");
    unplaced(&chain, NODE);
    placed_for(&chain, OWNER_KEY, NODE, Some(&[named]));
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
        let said = answering_to(&self.chain, agent);
        let (mut refused, waited) = (self.refused(), queued(&self.chain).len());
        self.asks_at(agent, model_wire::TURN);
        let waits = queued(&self.chain).len() > waited;
        match said {
            Answering::Now(_) => assert!(!waits),
            Answering::Later => {}
            Answering::Held(_) => assert!(waits),
            Answering::Refused(why) => refused.push(format!("unauthorized: {why}")),
            Answering::Never => panic!("the network has an account of it"),
        }
        assert_eq!(self.refused(), refused, "what {agent} was told before");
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
        "unauthorized: no computer that holds an account of anthropic takes the calls of other (account {}): its owner says in Nodes, under Models, whom it answers",
        world.other
    );
    assert_eq!(world.refused(), [why]);
    assert!(queued(&world.chain).is_empty());
    world.asks(world.named);
    assert_eq!(pending(&world.chain, NODE).len(), 1);
}

#[test]
fn an_agent_is_told_beforehand_what_the_computers_that_take_its_calls_have_for_it() {
    let world = one_computer_answers_one_agent();
    let chain = &world.chain;
    assert!(matches!(
        answering_to(chain, world.other),
        Answering::Refused(_)
    ));
    assert_eq!(answering_to(chain, world.named), Answering::Now(1));
    let of_nobody = answering(chain, "anthropic", None);
    assert_eq!(of_nobody, Answering::Now(1), "it is asked of no agent");

    add_as(chain, OWNER_KEY, OTHER, "open", BASE).unwrap();
    assert_eq!(answering_to(chain, world.other), Answering::Later);
    let why = "could not open account".to_owned();
    took(
        chain,
        OTHER,
        "anthropic",
        "open",
        State::Failed(why.clone()),
    )
    .unwrap();
    assert_eq!(answering_to(chain, world.other), Answering::Held(why));
    assert_eq!(answering_to(chain, world.named), Answering::Now(1));
    world.asks(world.other);
    say(chain, OWNER_KEY, OTHER, "open");
    assert_eq!(answering_to(chain, world.other), Answering::Now(1));
    assert_eq!(answering_to(chain, world.named), Answering::Now(2));

    let world = one_computer_answers_one_agent();
    let chain = &world.chain;
    world.asks(world.named);
    chain.at(2, 0);
    node_says(chain, NODE, &denied(chain, 1, Some(100_000))).unwrap();
    assert_eq!(answering_to(chain, world.named), Answering::Later);
    let other = answering_to(chain, world.other);
    assert!(matches!(other, Answering::Refused(_)), "{other:?}");
}

#[test]
fn whether_an_agent_is_answered_is_asked_again_as_whom_a_computer_takes_changes_and_not_at_a_call()
{
    let world = one_computer_answers_one_agent();
    let chain = &world.chain;
    let (said, standing) = chain.stand(|| answering_to(chain, world.other));
    assert!(matches!(said, Answering::Refused(_)), "{said:?}");
    let nothing = Vec::<String>::new();
    world.asks(world.named);
    world.asks(world.other);
    assert_eq!(chain.moved(&standing), nothing);
    placed_for(chain, OWNER_KEY, NODE, Some(&[world.named, world.other]));
    assert_ne!(chain.moved(&standing), nothing);
    assert_eq!(answering_to(chain, world.other), Answering::Now(1));
}

/// Whom RIVAL answered of those who asked, by their place among them. Its owner is OTHER_KEY's.
fn answered_at_rival(world: &World, askers: &[AccountNumber]) -> Vec<bool> {
    let ask_one = |asker: &AccountNumber| {
        let before = pending(&world.chain, RIVAL).len();
        world.asks(*asker);
        pending(&world.chain, RIVAL).len() > before
    };
    askers.iter().map(ask_one).collect()
}

#[test]
fn a_computer_answers_an_agent_of_somebody_else_only_once_the_network_chose_it() {
    let chain = where_agents_are_made();
    this_code_lands(&chain);
    let named = agent(&chain, "named");
    let theirs = agent_of(&chain, OTHER_KEY, "theirs");
    unplaced(&chain, RIVAL);
    placed_for(&chain, OTHER_KEY, RIVAL, Some(&[named, theirs]));
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let world = World {
        chain,
        named,
        other: theirs,
    };
    let answered = answered_at_rival(&world, &[named, theirs]);
    assert_eq!(answered, [false, true], "its owner would steer the first");

    let env = world.chain.env(PROGRAM);
    let ctx = world.chain.host(PROGRAM).query(env);
    let slot = halo_queue::placed_on(&ctx, &RIVAL).unwrap().unwrap().id;
    let the_network_chooses_it = halo::Op::ChangeTerms {
        id: slot,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: Some(false),
        add_callers: Vec::new(),
        remove_callers: Vec::new(),
    };
    let ask =
        (ctx.env()).ask_to_vote_instead(abi::role::HALO, &abi::encode(&the_network_chooses_it));
    let why = format!(
        "unauthorized: no computer that holds an account of anthropic takes the calls of named (account {named}): computer {} lets them in, but whoever answers an agent steers it, so model takes the answers of an agent only from a computer of whoever manages it or from one the network sends its work to. The validators' vote makes slot {slot} one of those, with halo's ChangeTerms and reserved false. {ask}",
        abi::hex(&RIVAL)
    );
    assert_eq!(world.refused(), [why]);

    let by_the_vote = Origin::Program("valset".into());
    world
        .chain
        .submit(by_the_vote, halo::PROGRAM, &the_network_chooses_it)
        .unwrap();
    assert_eq!(answered_at_rival(&world, &[named, theirs]), [true, true]);
}

#[test]
fn whoever_a_computer_is_lent_to_is_not_answered_there_either() {
    let chain = where_agents_are_made();
    this_code_lands(&chain);
    let lent = agent(&chain, "lent");
    let theirs = agent_of(&chain, OTHER_KEY, "theirs");
    works_for_owners(&chain);
    unplaced(&chain, RIVAL);
    placed_for(&chain, OTHER_KEY, RIVAL, None);
    lends(&chain, OTHER_KEY, lent);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let world = World {
        chain,
        named: lent,
        other: theirs,
    };
    assert_eq!(answered_at_rival(&world, &[lent, theirs]), [false, true]);
}

#[test]
fn whom_a_computer_answered_before_goes_on_there_until_model_is_off_it() {
    let chain = where_agents_are_made();
    let person = user(&chain, b"third-key", "Third");
    let named = agent_of(&chain, b"third-key", "named");
    let lent = agent(&chain, "lent");
    works_for_owners(&chain);
    unplaced(&chain, RIVAL);
    placed_for(&chain, OTHER_KEY, RIVAL, Some(&[person, named]));
    lends(&chain, OTHER_KEY, lent);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let world = World {
        chain,
        named,
        other: lent,
    };
    let chain = &world.chain;
    let before = answered_at_rival(&world, &[named, lent]);
    assert_eq!(before, [true, false], "RIVAL names those it answers alone");
    this_code_lands(chain);
    assert_eq!(answered_at_rival(&world, &[named, lent]), before);

    let later = agent_of(chain, b"third-key", "later");
    placed_for(chain, OTHER_KEY, RIVAL, Some(&[named, later, lent]));
    assert_eq!(
        answered_at_rival(&world, &[named, later, lent]),
        [true, true, false],
        "later is of somebody whom RIVAL answered, and lent of somebody it never did"
    );

    unplaced(chain, RIVAL);
    let theirs = agent_of(chain, OTHER_KEY, "theirs");
    placed_for(chain, OTHER_KEY, RIVAL, Some(&[named, later, theirs]));
    assert_eq!(
        answered_at_rival(&world, &[named, later, theirs]),
        [false, false, true]
    );
}

#[test]
fn a_computer_that_was_lent_or_open_to_all_goes_on_so_until_model_is_off_it() {
    let goes_on = |open: bool| {
        let chain = where_agents_are_made();
        let lent = agent(&chain, "lent");
        works_for_owners(&chain);
        unplaced(&chain, RIVAL);
        placed_for(&chain, OTHER_KEY, RIVAL, None);
        match open {
            true => open_to_all_by_name(&chain, RIVAL),
            false => lends(&chain, OTHER_KEY, lent),
        }
        say(&chain, OTHER_KEY, RIVAL, "rival");
        this_code_lands(&chain);
        let world = World {
            chain,
            named: lent,
            other: lent,
        };
        assert_eq!(answered_at_rival(&world, &[lent]), [true]);
        unplaced(&world.chain, RIVAL);
        lost(&world.chain, RIVAL).unwrap();
        placed_for(&world.chain, OTHER_KEY, RIVAL, None);
        let theirs = agent_of(&world.chain, OTHER_KEY, "theirs");
        assert_eq!(answered_at_rival(&world, &[lent, theirs]), [false, true]);
    };
    goes_on(false);
    goes_on(true);
}

fn works_for_owners(chain: &MockChain) {
    let works = halo::Op::ForOwners {
        program: PROGRAM.into(),
        starts: Some(false),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &works).unwrap();
}

fn lends(chain: &MockChain, key: &[u8], to: AccountNumber) {
    let lend = halo::Op::LendTo {
        add: vec![to],
        remove: Vec::new(),
    };
    chain
        .submit(Origin::Signed(key.to_vec()), halo::PROGRAM, &lend)
        .unwrap();
}

fn open_to_all_by_name(chain: &MockChain, node: [u8; 32]) {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let slot = halo_queue::placed_on(&ctx, &node).unwrap().unwrap().id;
    let ruled = halo_queue::terms_of(&ctx, slot).unwrap();
    let anyone = halo::Op::Terms {
        id: slot,
        terms: Some(halo::Terms {
            callers: None,
            ..ruled
        }),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &anyone).unwrap();
}

#[test]
fn a_computer_that_works_for_its_owner_takes_the_calls_of_an_agent_they_make_later() {
    let says = Model::ON_A_COMPUTER.unwrap();
    assert!(says.has_switch, "what has the vote let it work for owners");
    let World { chain, .. } = one_computer_answers_one_agent();
    works_for_owners(&chain);
    placed_for(&chain, OWNER_KEY, NODE, None);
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
