//! Whose calls an account takes: those its computer's slot takes, as halo's terms say, whether the
//! call comes now, waits for an account or is handed on by another. One computer here was placed by its
//! owner for themselves, whose slot takes only a call that names it, and the network sends the other its work.
//! The list of models alone is read for whoever no computer takes. What an agent is told before it asks
//! is what becomes of its call, which every call asked here is held to.
use super::by_trait::{answering, answering_to};
use super::*;

struct World {
    chain: MockChain,
    named: AccountNumber,
    other: AccountNumber,
}

pub(super) fn agent(chain: &MockChain, name: &str) -> AccountNumber {
    agent_of(chain, OWNER_KEY, name)
}

pub(super) fn agent_of(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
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

pub(super) fn this_code_lands(chain: &MockChain) {
    let is_done = || {
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        moves::are_done(&ctx, crate::upgrade::MOVES).unwrap()
    };
    while !is_done() {
        let anybody = Origin::Signed(OTHER_KEY.to_vec());
        chain.submit(anybody, PROGRAM, &Op::CarryOn).unwrap();
    }
}

fn placed_for(chain: &MockChain, node: [u8; 32], callers: &[AccountNumber]) {
    placed_anew(chain, node, &[Grant::Http, Grant::Secrets], callers);
}

fn one_computer_answers_one_agent() -> World {
    let chain = where_agents_are_made();
    this_code_lands(&chain);
    let named = agent(&chain, "named");
    let other = agent(&chain, "other");
    placed_for(&chain, NODE, &[named]);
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
fn a_call_no_computer_takes_is_refused_with_whom_to_ask_where_nobody_can_be_asked() {
    let world = one_computer_answers_one_agent();
    world.asks(world.other);
    let lets_in = halo::Callers::Named(vec![world.other]);
    let does = [Grant::Http, Grant::Secrets];
    let place = halo::placing(&abi::hex(&NODE), PROGRAM, &does, &lets_in);
    let [why] = world.refused().try_into().unwrap();
    assert!(why.starts_with("unauthorized: "), "{why}");
    for told in [&format!("other (account {})", world.other), &place] {
        assert!(why.contains(told), "{why}");
    }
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
    placed_for(chain, NODE, &[world.named, world.other]);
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

fn the_networks_work_for_rival() -> halo::Op {
    halo::Op::SendWork {
        node: RIVAL.to_vec(),
        program: PROGRAM.to_owned(),
        sends: true,
    }
}

fn sends_its_work_to_rival(chain: &MockChain) {
    let by_the_vote = Origin::Program("valset".into());
    chain
        .submit(by_the_vote, halo::PROGRAM, &the_networks_work_for_rival())
        .unwrap();
}

#[test]
fn a_computer_answers_an_agent_of_somebody_else_only_once_the_network_chose_it() {
    let chain = where_agents_are_made();
    this_code_lands(&chain);
    let named = agent(&chain, "named");
    let theirs = agent_of(&chain, OTHER_KEY, "theirs");
    placed_for(&chain, RIVAL, &[named, theirs]);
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
    let the_network_chooses_it = the_networks_work_for_rival();
    let ask =
        (ctx.env()).ask_to_vote_instead(abi::role::HALO, &abi::encode(&the_network_chooses_it));
    let why = format!(
        "unauthorized: no computer that holds an account of anthropic takes the calls of named (account {named}): computer {} lets them in, but whoever answers an agent steers it, so model takes the answers of an agent only from a computer of whoever manages it or from one the network sends its work to. The validators' vote makes it one of those, with halo's SendWork. {ask}",
        abi::hex(&RIVAL)
    );
    assert_eq!(world.refused(), [why]);

    sends_its_work_to_rival(&world.chain);
    assert_eq!(answered_at_rival(&world, &[named, theirs]), [true, true]);
}

/// RIVAL answered anyone before this code came, though its owner names one agent there.
fn rival_answered_anyone() -> World {
    let chain = where_agents_are_made();
    let named = agent(&chain, "named");
    let other = agent(&chain, "other");
    placed_for(&chain, RIVAL, &[named]);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let world = World {
        chain,
        named,
        other,
    };
    let both = [named, other];
    assert_eq!(answered_at_rival(&world, &both), [true, true]);
    this_code_lands(&world.chain);
    assert_eq!(answered_at_rival(&world, &both), [true, true]);
    world
}

#[test]
fn a_computer_that_answered_anyone_goes_on_past_its_list_until_model_is_off_it() {
    let world = rival_answered_anyone();
    let chain = &world.chain;
    let both = [world.named, world.other];
    lost(chain, RIVAL).expect_err("whom it answers has not changed");
    sends_its_work_to_rival(chain);
    assert_eq!(answered_at_rival(&world, &both), [true, true]);

    let theirs = agent_of(chain, OTHER_KEY, "theirs");
    placed_for(chain, RIVAL, &[world.named, theirs]);
    let since = answered_at_rival(&world, &[world.named, theirs]);
    assert_eq!(since, [false, true]);
}

#[test]
fn the_list_of_a_computer_that_answered_anyone_holds_for_good_once_its_owner_says_another() {
    let world = rival_answered_anyone();
    let World {
        chain,
        named,
        other,
    } = &world;
    let later = agent(chain, "later");
    let slot = halo::mock::slot_on(chain, &RIVAL, PROGRAM).unwrap();
    halo::mock::changes_whom(chain, OTHER_KEY, slot, &[later], &[]);
    lost(chain, RIVAL).unwrap();
    let answered = answered_at_rival(&world, &[*named, later, *other]);
    assert_eq!(answered, [true, true, false]);
    let does = [Grant::Http, Grant::Secrets];
    let lets_it_in = halo::Callers::Named(vec![*other]);
    let place = halo::placing(&abi::hex(&RIVAL), PROGRAM, &does, &lets_it_in);
    let [why] = world.refused().try_into().unwrap();
    assert!(why.contains(&place), "{why}");
    halo::mock::changes_whom(chain, OTHER_KEY, slot, &[], &[later]);
    let answered = answered_at_rival(&world, &[*named, later, *other]);
    assert_eq!(answered, [true, false, false], "it names whom it named");

    let world = rival_answered_anyone();
    let opens = |open| {
        let op = halo::Op::OpenMachine {
            node: RIVAL.to_vec(),
            open,
        };
        let its_owner = Origin::Signed(OTHER_KEY.to_vec());
        (world.chain).submit(its_owner, halo::PROGRAM, &op).unwrap();
    };
    opens(true);
    lost(&world.chain, RIVAL).unwrap();
    opens(false);
    let answered = answered_at_rival(&world, &[world.named, world.other]);
    assert_eq!(answered, [true, false]);
}

/// Whom RIVAL answers of two agents of its owner's, who names the first there, and one of somebody else's,
/// before this code lands where code that made `walks` ran, and after.
fn answered_where_code_made(walks: &[&str]) -> [Vec<bool>; 2] {
    let chain = where_agents_are_made();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for walk in walks {
        store::REACHED.put(&ctx, &(*walk).to_owned(), &store::MoveReached::End);
    }
    crate::steered::NOTED.begun(&ctx);
    drop(ctx);
    let named = agent_of(&chain, OTHER_KEY, "named");
    let second = agent_of(&chain, OTHER_KEY, "second");
    let other = agent(&chain, "other");
    placed_for(&chain, RIVAL, &[named]);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let world = World {
        chain,
        named,
        other,
    };
    let three = [named, second, other];
    let before = answered_at_rival(&world, &three);
    this_code_lands(&world.chain);
    [before, answered_at_rival(&world, &three)]
}

const NOTED_WHO_ANSWERED_ANYONE: &str = "whom a computer the network did not choose answered";

#[test]
fn a_computer_placed_where_model_asked_whose_it_is_alone_goes_on_with_all_its_owners_agents() {
    let answered = answered_where_code_made(&[NOTED_WHO_ANSWERED_ANYONE]);
    assert_eq!(answered, [[true, true, false], [true, true, false]]);
}

#[test]
fn a_computer_goes_by_its_list_where_model_asked_halo_before() {
    let asked_halo = "computers that answer their owner alone";
    let answered = answered_where_code_made(&[NOTED_WHO_ANSWERED_ANYONE, asked_halo]);
    assert_eq!(answered, [[true, false, false], [true, false, false]]);
}

#[test]
fn accounts_noted_at_a_computer_go_on_there_with_their_agents_until_model_is_off_it() {
    let chain = where_agents_are_made();
    this_code_lands(&chain);
    let person = user(&chain, b"third-key", "Third");
    let named = agent_of(&chain, b"third-key", "named");
    let other = agent(&chain, "other");
    placed_for(&chain, RIVAL, &[person, named, other]);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    let noted = crate::steered::Answered {
        slot: halo::mock::slot_on(&chain, &RIVAL, PROGRAM).unwrap(),
        answers: Some(vec![person]),
    };
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::steered::ANSWERED.put(&ctx, &RIVAL.to_vec(), &noted);
    drop(ctx);
    let world = World {
        chain,
        named,
        other,
    };
    assert_eq!(answered_at_rival(&world, &[named, other]), [true, false]);
    placed_for(&world.chain, RIVAL, &[named, other]);
    assert_eq!(answered_at_rival(&world, &[named, other]), [false, false]);
}

fn open_to_all_by_name(chain: &MockChain, node: [u8; 32]) {
    let does = [Grant::Http, Grant::Secrets];
    let everyone = halo::Callers::Everyone;
    halo::mock::places(chain, OTHER_KEY, &node, PROGRAM, &does, everyone);
}

#[test]
fn a_computer_that_was_open_to_all_goes_on_so_until_model_is_off_it() {
    let chain = where_agents_are_made();
    let anybody = agent(&chain, "anybody");
    let theirs = agent_of(&chain, OTHER_KEY, "theirs");
    unplaced(&chain, RIVAL);
    open_to_all_by_name(&chain, RIVAL);
    say(&chain, OTHER_KEY, RIVAL, "rival");
    this_code_lands(&chain);
    let world = World {
        chain,
        named: anybody,
        other: theirs,
    };
    let both = [anybody, theirs];
    assert_eq!(answered_at_rival(&world, &both), [true, true]);
    unplaced(&world.chain, RIVAL);
    lost(&world.chain, RIVAL).unwrap();
    open_to_all_by_name(&world.chain, RIVAL);
    assert_eq!(answered_at_rival(&world, &both), [false, true]);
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
