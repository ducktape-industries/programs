//! Requests whose words stand encrypted: who asks one, whom the chain says has to tell its words and to
//! which computer, which computer that is, and what of an answer lands.
use ::program::within::Sealed;
use encryption_role::{KEY_BEHIND, Key, Resource, Sealed as Encrypted};
use harness_provider_trait::{self as provider, LookedUp, Lookup, Request};
use sealed_words::{Holds, Part, Text};

use super::callers::{agent, agent_of};
use super::*;
use crate::talk::{Asks, Own, OwnRound, Telling};

const NEWEST: u32 = 2;

const KEEPS_KEYS: &str = "acme/keys";

/// The program with the keys, which says of any talk that its key is at [`NEWEST`].
struct Keys;

impl Program for Keys {
    const NAME: &'static str = KEEPS_KEYS;
    type Op = ();
    type Query = encryption_role::Query;
    type Reply = encryption_role::Reply;

    fn query(_: &QueryCtx, asked: encryption_role::Query) -> Result<encryption_role::Reply, Error> {
        let encryption_role::Query::Key { thing } = asked else {
            panic!("only a key is asked about: {asked:?}");
        };
        Ok(encryption_role::Reply::Key(Some(Key {
            version: NEWEST,
            is_current: true,
            bound_to: thing.program,
            public: None,
        })))
    }
}

fn network() -> MockChain {
    let roles = MockHost::roles_and(MockHost::roles(), encryption_role::ROLE, KEEPS_KEYS);
    let mut chain = founded_on(roles);
    chain.seat::<Keys>(KEEPS_KEYS);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HARNESS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    chain
}

fn own(person: AccountNumber, agent: AccountNumber) -> Own {
    Own {
        person,
        agent,
        of: Resource::new("chat", "room", "dm"),
        item: format!("{agent}/12"),
    }
}

fn named(name: &str) -> Delivery {
    Delivery::Named {
        name: name.as_bytes().to_vec(),
    }
}

fn sends(chain: &MockChain, agent: AccountNumber, asked: &provider::Op) {
    let asked = Fake::RawAs(agent, Sealed::of::<provider::Op>(asked).bytes());
    let someone = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(someone, HARNESS, &asked).unwrap();
}

fn asks_delivered(chain: &MockChain, asker: AccountNumber, own: Own, delivery: Delivery) {
    let request = Request {
        provider: "anthropic".into(),
        talk: None,
        needs: None,
        head: Head {
            method: Method::Post,
            target: model_wire::TURN.into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery,
    };
    sends(chain, asker, &provider::Op::RequestOwn { request, own });
}

fn asks(chain: &MockChain, own: Own) {
    asks_delivered(chain, own.agent, own, named("round 1"));
}

fn looks_up(chain: &MockChain, own: Own) {
    let agent = own.agent;
    let asked = provider::Op::LookUpOwn {
        provider: "anthropic".into(),
        lookup: Lookup {
            asks: vec![4],
            input: "encrypted".into(),
        },
        delivery: named("round 1"),
        own,
    };
    sends(chain, agent, &asked);
}

/// Why the last ask was turned down as it came.
fn refusal(chain: &MockChain) -> String {
    let refused = answers(chain, HARNESS).pop().expect("it was turned down");
    refused.unwrap_err().code.to_string()
}

fn rounds(chain: &MockChain, person: AccountNumber) -> Vec<OwnRound> {
    let asked = Query::OwnRounds {
        person,
        page: PageRequest::first(10),
    };
    let Reply::OwnRounds(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("OwnRounds answers OwnRounds");
    };
    let read = page.items.iter().map(|round| round.read().unwrap());
    read.collect()
}

/// The computers that may answer what `person` says to `agent`, as the chain tells whoever asks.
fn may_answer(chain: &MockChain, person: AccountNumber, agent: AccountNumber) -> Vec<Vec<u8>> {
    let asked = provider::Query::OwnAnsweredOn {
        provider: "anthropic".into(),
        person,
        agent,
    };
    let asked = Sealed::of::<provider::Op>(&asked);
    let provider::Reply::OwnAnsweredOn(nodes) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("OwnAnsweredOn answers OwnAnsweredOn");
    };
    nodes
}

fn answers_at(chain: &MockChain, person: AccountNumber) -> Vec<u8> {
    let [round] = rounds(chain, person).try_into().unwrap();
    round.at.expect("a computer answers it").node
}

fn may_tell(chain: &MockChain, node: [u8; 32], turn: u64, key: &[u8]) -> Option<Telling> {
    let asked = Query::MayTell {
        call: 1,
        turn,
        node: node.to_vec(),
        key: key.to_vec(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::MayTell(telling) => telling,
        other => panic!("{other:?}"),
    }
}

fn part(item: &str, version: Option<u32>) -> String {
    let text = Text::new(item, [3; 32], b"3,100 a month");
    let sealed = version.map(|version| Encrypted {
        version,
        bytes: vec![1; 90],
    });
    let blank = Part::blank(Holds::Words, &text, false).unwrap();
    Part { sealed, ..blank }.token()
}

fn output(body: String) -> Report {
    let response = Response {
        status: 200,
        headers: Vec::new(),
        body: body.into_bytes(),
    };
    let output = Answer::Output(abi::encode(&response));
    Report::Answer(output, evidence(Use::Completed))
}

/// The node answers in a later block than the one that gave it the call.
fn lands(chain: &MockChain, report: Report) -> Result<Vec<u8>, Error> {
    chain.at(chain.env(PROGRAM).height + 1, 0);
    node_says(chain, NODE, &on_attempt(chain, 1, report))
}

#[test]
fn a_round_is_named_to_its_person_alone_with_the_computer_that_answers_until_it_ends() {
    let chain = network();
    say(&chain, OWNER_KEY, NODE, "a");
    let (person, agent) = (account_of(&chain, OTHER_KEY), agent(&chain, "chief"));
    asks(&chain, own(person, agent));
    let [round] = rounds(&chain, person).try_into().unwrap();
    assert_eq!((round.call, &round.own), (1, &own(person, agent)));
    assert!(matches!(round.asks, Asks::Model(_)));
    let at = round.at.unwrap();
    assert_eq!((at.node.as_slice(), at.turn), (NODE.as_slice(), 1));
    assert_eq!(rounds(&chain, account_of(&chain, OWNER_KEY)), []);

    let telling = may_tell(&chain, NODE, 1, OTHER_KEY).expect("their app tells it");
    assert_eq!((telling.call.id, telling.attempt.turn), (1, 1));
    assert_eq!(may_tell(&chain, NODE, 1, OWNER_KEY), None);
    assert_eq!(may_tell(&chain, OTHER, 1, OTHER_KEY), None);
    assert_eq!(may_tell(&chain, NODE, 2, OTHER_KEY), None);

    lands(&chain, output(part(&format!("{agent}/12/0"), Some(NEWEST)))).unwrap();
    assert_eq!(rounds(&chain, person), []);
    assert_eq!(may_tell(&chain, NODE, 1, OTHER_KEY), None);
}

#[test]
fn a_round_that_waits_for_an_account_names_no_computer_yet() {
    let chain = network();
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    let (person, agent) = (account_of(&chain, OTHER_KEY), agent(&chain, "chief"));
    asks(&chain, own(person, agent));
    let [waits] = rounds(&chain, person).try_into().unwrap();
    assert_eq!(waits.at, None, "its account is still being checked");
    took(&chain, NODE, "anthropic", "a", State::Ready).unwrap();
    let [round] = rounds(&chain, person).try_into().unwrap();
    assert_eq!(round.at.map(|at| at.node), Some(NODE.to_vec()));
}

#[test]
fn only_the_program_that_runs_an_agent_asks_with_what_was_said_to_it() {
    let chain = network();
    say(&chain, OWNER_KEY, NODE, "a");
    let person = account_of(&chain, OTHER_KEY);
    let (one, other) = (agent(&chain, "chief"), agent(&chain, "tech"));
    asks_delivered(&chain, one, own(person, other), named("round 1"));
    assert_eq!(refusal(&chain), code::UNAUTHORIZED);
    let of_another = Own {
        item: format!("{other}/12"),
        ..own(person, one)
    };
    asks(&chain, of_another);
    assert_eq!(refusal(&chain), code::INVALID_INPUT);
    asks_delivered(&chain, one, own(person, one), streamed());
    assert_eq!(refusal(&chain), code::INVALID_INPUT);
    assert_eq!(rounds(&chain, person), []);
}

#[test]
fn an_answer_lands_whole_and_encrypted_under_the_key_there_is_now() {
    let chain = network();
    say(&chain, OWNER_KEY, NODE, "a");
    let (person, agent) = (account_of(&chain, OTHER_KEY), agent(&chain, "chief"));
    asks(&chain, own(person, agent));
    let item = format!("{agent}/12/0");
    let refused = |report| lands(&chain, report).unwrap_err().code.to_string();
    assert_eq!(refused(output(part(&item, None))), code::INVALID_INPUT);
    let of_another_answer = part(&format!("{agent}/120/0"), Some(NEWEST));
    assert_eq!(refused(output(of_another_answer)), code::INVALID_INPUT);
    let piece = Report::Events(vec![Event {
        id: 1,
        seq: 0,
        data: b"in the clear".to_vec(),
    }]);
    assert_eq!(refused(piece), code::INVALID_INPUT);
    let under_the_last_key = part(&item, Some(NEWEST - 1));
    assert_eq!(refused(output(under_the_last_key)), KEY_BEHIND);
    assert_eq!(
        rounds(&chain, person).len(),
        1,
        "it goes on until one lands"
    );
    lands(&chain, output(part(&item, Some(NEWEST)))).unwrap();
    assert_eq!(rounds(&chain, person), []);
}

#[test]
fn a_persons_own_computer_answers_the_agents_that_act_for_them_and_no_other() {
    let chain = network();
    say(&chain, OTHER_KEY, RIVAL, "first");
    say(&chain, OWNER_KEY, NODE, "theirs");
    let person = account_of(&chain, OWNER_KEY);
    let of_theirs = agent(&chain, "chief");
    let of_another = agent_of(&chain, OTHER_KEY, "tech");
    assert_eq!(may_answer(&chain, person, of_theirs), [NODE.to_vec()]);
    let not_theirs = may_answer(&chain, person, of_another);
    assert!(not_theirs.contains(&RIVAL.to_vec()));
    asks(&chain, own(person, of_theirs));
    assert_eq!(answers_at(&chain, person), NODE);
    let chain = network();
    say(&chain, OTHER_KEY, RIVAL, "first");
    say(&chain, OWNER_KEY, NODE, "theirs");
    assert_eq!(agent(&chain, "chief"), of_theirs);
    assert_eq!(agent_of(&chain, OTHER_KEY, "tech"), of_another);
    asks(&chain, own(person, of_another));
    assert_eq!(answers_at(&chain, person), RIVAL);
}

#[test]
fn what_an_agent_looks_up_goes_where_its_rounds_go_and_the_asker_learns_which_computer_that_is() {
    let chain = network();
    say(&chain, OTHER_KEY, RIVAL, "first");
    say(&chain, OWNER_KEY, NODE, "theirs");
    let (person, agent) = (account_of(&chain, OWNER_KEY), agent(&chain, "chief"));
    looks_up(&chain, own(person, agent));
    let [round] = rounds(&chain, person).try_into().unwrap();
    let Asks::LooksUp(lookup) = round.asks else {
        panic!("{:?} looks nothing up", round.asks);
    };
    assert_eq!(lookup.input, "encrypted");
    let answered_at = || {
        let delivery = named("round 1");
        let asked = Sealed::of::<provider::Op>(&provider::Query::AnsweredAt { delivery });
        let by_the_asker = Origin::Program(HARNESS.into());
        match chain.query_as(by_the_asker, PROGRAM, &asked).unwrap() {
            provider::Reply::AnsweredAt(node) => node,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(answered_at(), Some(NODE.to_vec()));
    let looked_up = LookedUp {
        found: part(&format!("{agent}/12/0"), Some(NEWEST)),
        failed: false,
        at: 1,
    };
    let found = Answer::Output(abi::encode(&looked_up));
    lands(&chain, Report::Answer(found, Evidence::default())).unwrap();
    assert_eq!(answered_at(), None);
}
