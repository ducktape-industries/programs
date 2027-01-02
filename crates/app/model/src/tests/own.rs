//! Requests whose words stand encrypted: who asks one, whom the chain says has to tell its words and to
//! which computer, which computer that is, for how long it has the words of a talk and answers by them, what
//! it is told of those that come meanwhile, and what of an answer lands.
use ::program::within::Sealed;
use encryption_role::{KEY_BEHIND, Key, Resource, Sealed as Encrypted};
use harness_provider_trait::Request;
use sealed_asks_trait::{self as provider, LookedUp, Lookup};
use sealed_words::{Holds, Part, Text};

use super::callers::{agent, agent_of};
use super::*;
use crate::talk::{Asks, Due, Now, Own, OwnRound, Telling};

const NEWEST: u32 = 2;

const KEEPS_KEYS: &str = "acme/keys";
const MINA: &[u8] = b"mina-key";
/// The key of the file that a computer is told all of a talk by.
const WHOLE: &[u8] = b"sealed to that computer";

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
        item: format!("{agent}/12/1"),
        talk: "12".into(),
        readable: Vec::new(),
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

fn request(delivery: Delivery) -> Request {
    Request {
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
    }
}

fn asks_delivered(chain: &MockChain, asker: AccountNumber, own: Own, delivery: Delivery) {
    let request = request(delivery);
    sends(chain, asker, &provider::Op::RequestOwn { request, own });
}

/// Asks as a conversation does that `account` holds as it was last sent.
fn asks_held_by(chain: &MockChain, own: Own, account: &str) {
    let mut request = request(named("round 1"));
    let holder = (model_wire::budget::ACCOUNT.to_owned(), account.to_owned());
    request.head.headers.push(holder);
    sends(chain, own.agent, &provider::Op::RequestOwn { request, own });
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
    nodes.expect("it answers what is encrypted for that provider")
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

    lands(
        &chain,
        output(part(&format!("{agent}/12/1/0"), Some(NEWEST))),
    )
    .unwrap();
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
        item: format!("{other}/12/1"),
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
    let item = format!("{agent}/12/1/0");
    let refused = |report| lands(&chain, report).unwrap_err().code.to_string();
    assert_eq!(refused(output(part(&item, None))), code::INVALID_INPUT);
    let of_another_answer = part(&format!("{agent}/12/10/0"), Some(NEWEST));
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
        found: part(&format!("{agent}/12/1/0"), Some(NEWEST)),
        failed: false,
        at: 1,
    };
    let found = Answer::Output(abi::encode(&looked_up));
    lands(&chain, Report::Answer(found, Evidence::default())).unwrap();
    assert_eq!(answered_at(), None);
}

fn says_it_was_told(
    chain: &MockChain,
    node: [u8; 32],
    (call, upto): (u64, Option<u64>),
    key: &[u8],
) -> Result<Vec<u8>, Error> {
    let attempt = assignment(chain, call).unwrap().attempt;
    let key = key.to_vec();
    node_says(chain, node, &Op::OwnTold { attempt, key, upto })
}

/// `node` says that it has the words of `call`, and in which block.
fn is_told(chain: &MockChain, node: [u8; 32], call: u64) -> Result<u64, Error> {
    says_it_was_told(chain, node, (call, None), WHOLE)?;
    Ok(chain.env(PROGRAM).height)
}

/// `node` says that it has the words it was told at `since` no more, and removed so many of their files.
fn forgets(chain: &MockChain, node: [u8; 32], own: &Own, (since, files): (u64, u64)) {
    let forgotten = Op::OwnForgotten {
        agent: own.agent,
        talk: own.talk.clone(),
        since,
        files,
    };
    node_says(chain, node, &forgotten).unwrap();
}

fn passes_a_block(chain: &MockChain) {
    chain.at(chain.env(PROGRAM).height + 1, 0);
}

fn now(chain: &MockChain, node: [u8; 32], own: &Own, since: u64) -> Now {
    let asked = Query::OwnDue {
        node: node.to_vec(),
        agent: own.agent,
        talk: own.talk.clone(),
        since,
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::OwnDue(now) => now,
        other => panic!("{other:?}"),
    }
}

/// The calls that `node` has to answer by the words it was told at `since`. None once it lets go of them.
fn due(chain: &MockChain, node: [u8; 32], own: &Own, since: u64) -> Option<Vec<Due>> {
    now(chain, node, own, since).due
}

/// Whether the talk's next request waits for no app, as the asking program reads it.
fn is_held(chain: &MockChain, own: &Own) -> bool {
    let asked = provider::Query::OwnHeld {
        agent: own.agent,
        talk: own.talk.clone(),
    };
    match chain
        .query(PROGRAM, &Sealed::of::<provider::Op>(&asked))
        .unwrap()
    {
        provider::Reply::OwnHeld(is_held) => is_held,
        other => panic!("{other:?}"),
    }
}

fn rests(own: &Own) -> provider::Op {
    provider::Op::OwnRests {
        agent: own.agent,
        talk: own.talk.clone(),
    }
}

fn says(chain: &MockChain, own: &Own, words: &str) {
    let said = provider::Op::OwnSaid {
        agent: own.agent,
        talk: own.talk.clone(),
        words: words.into(),
    };
    sends(chain, own.agent, &said);
}

/// As the person whose agents these are.
fn manages(chain: &MockChain, op: &identity::Op) {
    let manager = Origin::Signed(OWNER_KEY.to_vec());
    chain.submit(manager, identity::PROGRAM, op).unwrap();
}

/// What an app has to tell of the one open round's talk beside what the round asks, and how much that is.
fn untold(chain: &MockChain, own: &Own) -> Option<(Vec<String>, u64)> {
    let [round] = rounds(chain, own.person).try_into().unwrap();
    match round.asks {
        Asks::Said { words, upto } => {
            assert!(!round.is_told);
            Some((words, upto))
        }
        _ => None,
    }
}

/// The one open round of `own`'s person: which computer it is with, and whether that has its words.
fn stands(chain: &MockChain, own: &Own) -> (Vec<u8>, bool) {
    let [round] = rounds(chain, own.person).try_into().unwrap();
    (round.at.unwrap().node, round.is_told)
}

fn answered(own: &Own) -> Report {
    output(part(&format!("{}/0", own.item), Some(NEWEST)))
}

/// A talk of Mina's, who has no computer of her own, on a network with two that may answer. The first
/// could not send its first request, which went to the second.
fn a_talk_with_the_second_computer() -> (MockChain, Own) {
    let chain = network();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    let person = user(&chain, MINA, "Mina");
    let own = own(person, agent(&chain, "chief"));
    asks(&chain, own.clone());
    passes_a_block(&chain);
    node_says(&chain, NODE, &unsent(&chain, 1, false)).unwrap();
    passes_a_block(&chain);
    assert_eq!(stands(&chain, &own), (OTHER.to_vec(), false));
    (chain, own)
}

#[test]
fn a_computer_that_was_told_a_talk_is_given_its_next_requests_and_no_app_is_asked_again() {
    let (chain, own) = a_talk_with_the_second_computer();
    assert!(!is_held(&chain, &own));
    let since = is_told(&chain, OTHER, 1).unwrap();
    assert_eq!(stands(&chain, &own), (OTHER.to_vec(), true));
    let [told] = due(&chain, OTHER, &own, since).unwrap().try_into().unwrap();
    assert_eq!((told.call.id, told.attempt.turn), (1, 2));
    assert_eq!(told.under.map(|key| key.version), Some(NEWEST));
    assert_eq!(due(&chain, NODE, &own, since), None);
    let turn = assignment(&chain, 1).unwrap().attempt.turn;
    assert_eq!(may_tell(&chain, OTHER, turn, MINA), None, "it is told");
    let again = is_told(&chain, OTHER, 1).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE, "the first that told stands");

    passes_a_block(&chain);
    let first = on_attempt(&chain, 1, answered(&own));
    node_says(&chain, OTHER, &first).unwrap();
    assert_eq!(due(&chain, OTHER, &own, since), Some(Vec::new()));
    assert!(is_held(&chain, &own));

    asks_held_by(&chain, own.clone(), "a");
    let is_told_there = (OTHER.to_vec(), true);
    assert_eq!(
        stands(&chain, &own),
        is_told_there,
        "the words outweigh the account"
    );
    let [next] = due(&chain, OTHER, &own, since).unwrap().try_into().unwrap();
    assert_eq!(next.call.id, 2);
}

#[test]
fn a_talk_that_rests_is_let_go_of_and_only_the_program_that_runs_its_agent_says_so() {
    let (chain, own) = a_talk_with_the_second_computer();
    let since = is_told(&chain, OTHER, 1).unwrap();
    passes_a_block(&chain);
    let first = on_attempt(&chain, 1, answered(&own));
    node_says(&chain, OTHER, &first).unwrap();

    let anybody = Origin::Signed(OWNER_KEY.to_vec());
    let theirs = Fake::Raw(Sealed::of::<provider::Op>(&rests(&own)).bytes());
    chain.submit(anybody, STRANGER, &theirs).unwrap();
    let refused = answers(&chain, STRANGER).pop().unwrap().unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(is_held(&chain, &own));

    sends(&chain, own.agent, &rests(&own));
    assert_eq!(due(&chain, OTHER, &own, since), None);
    assert!(!is_held(&chain, &own));
    assert_eq!(now(&chain, OTHER, &own, since).files, [WHOLE.to_vec()]);
    asks(&chain, own.clone());
    assert_eq!(stands(&chain, &own), (NODE.to_vec(), false));
}

#[test]
fn a_computer_that_has_the_words_no_more_is_told_anew() {
    let (chain, own) = a_talk_with_the_second_computer();
    let since = is_told(&chain, OTHER, 1).unwrap();
    forgets(&chain, OTHER, &own, (since - 1, 1));
    forgets(&chain, NODE, &own, (since, 1));
    assert!(
        is_held(&chain, &own),
        "it is of an earlier time, or another's"
    );
    forgets(&chain, OTHER, &own, (since, 1));
    assert_eq!(due(&chain, OTHER, &own, since), None);
    assert_eq!(stands(&chain, &own), (OTHER.to_vec(), false));
    let turn = assignment(&chain, 1).unwrap().attempt.turn;
    assert!(may_tell(&chain, OTHER, turn, MINA).is_some());

    passes_a_block(&chain);
    let anew = is_told(&chain, OTHER, 1).unwrap();
    assert_eq!(due(&chain, OTHER, &own, since), None);
    assert!(due(&chain, OTHER, &own, anew).is_some());
}

#[test]
fn what_is_said_while_a_round_is_open_is_told_at_once_to_the_computer_that_has_the_talk() {
    let (chain, own) = a_talk_with_the_second_computer();
    says(&chain, &own, "one");
    assert_eq!(untold(&chain, &own), None, "the round itself is told first");
    let since = is_told(&chain, OTHER, 1).unwrap();
    assert_eq!(untold(&chain, &own), Some((vec!["one".into()], 1)));
    let turn = assignment(&chain, 1).unwrap().attempt.turn;
    assert!(may_tell(&chain, OTHER, turn, MINA).is_some());

    says(&chain, &own, "two");
    let beside = |upto, key: &[u8]| says_it_was_told(&chain, OTHER, (1, Some(upto)), key);
    beside(1, b"first").unwrap();
    assert_eq!(beside(1, b"late").unwrap_err().code, code::WRONG_STATE);
    assert_eq!(beside(3, b"more").unwrap_err().code, code::WRONG_STATE);
    assert_eq!(untold(&chain, &own), Some((vec!["two".into()], 2)));
    beside(2, b"second").unwrap();
    assert_eq!(stands(&chain, &own), (OTHER.to_vec(), true));
    assert_eq!(may_tell(&chain, OTHER, turn, MINA), None);
    let keys = [WHOLE, b"first", b"second"].map(<[u8]>::to_vec);
    assert_eq!(now(&chain, OTHER, &own, since).files, keys);

    passes_a_block(&chain);
    let first = on_attempt(&chain, 1, answered(&own));
    node_says(&chain, OTHER, &first).unwrap();
    says(&chain, &own, "the next round asks it anyway");
    asks(&chain, own.clone());
    assert_eq!(stands(&chain, &own), (OTHER.to_vec(), true));
}

#[test]
fn every_file_a_computer_was_told_a_talk_by_is_named_until_it_removed_them_all() {
    let (chain, own) = a_talk_with_the_second_computer();
    let since = is_told(&chain, OTHER, 1).unwrap();
    says(&chain, &own, "one");
    says_it_was_told(&chain, OTHER, (1, Some(1)), b"first").unwrap();
    forgets(&chain, OTHER, &own, (since, 1));
    let left = Now {
        due: None,
        files: vec![WHOLE.to_vec(), b"first".to_vec()],
    };
    let why = "it was told one more than it knew of";
    assert_eq!(now(&chain, OTHER, &own, since), left, "{why}");

    passes_a_block(&chain);
    let anew = is_told(&chain, OTHER, 1).unwrap();
    assert_eq!(untold(&chain, &own), Some((vec!["one".into()], 1)));
    assert_eq!(
        now(&chain, OTHER, &own, since),
        left,
        "a later telling has its own"
    );
    forgets(&chain, OTHER, &own, (since, 2));
    let nothing = Now {
        due: None,
        files: Vec::new(),
    };
    assert_eq!(now(&chain, OTHER, &own, since), nothing);
    assert_eq!(now(&chain, OTHER, &own, anew).files, [WHOLE.to_vec()]);

    sends(&chain, own.agent, &rests(&own));
    assert_eq!(now(&chain, OTHER, &own, anew).files, [WHOLE.to_vec()]);
    forgets(&chain, OTHER, &own, (anew, 1));
    assert_eq!(now(&chain, OTHER, &own, anew), nothing);
}

#[test]
fn a_computer_lets_go_of_a_talk_whose_agent_is_paused_and_is_told_it_once_that_goes_on() {
    let (chain, own) = a_talk_with_the_second_computer();
    let since = is_told(&chain, OTHER, 1).unwrap();
    let account = own.agent;
    manages(&chain, &identity::Op::Suspend { account });
    assert_eq!(due(&chain, OTHER, &own, since), None);
    let [round] = rounds(&chain, own.person).try_into().unwrap();
    assert_eq!((round.at, round.is_told), (None, false));
    forgets(&chain, OTHER, &own, (since, 1));
    let turn = assignment(&chain, 1).unwrap().attempt.turn;
    assert_eq!(may_tell(&chain, OTHER, turn, MINA), None);

    manages(&chain, &identity::Op::Resume { account });
    assert_eq!(stands(&chain, &own), (OTHER.to_vec(), false));
    assert!(may_tell(&chain, OTHER, turn, MINA).is_some());
}

#[test]
fn no_computer_keeps_the_words_said_to_an_agent_that_is_removed_or_run_by_nobody() {
    let ways: [fn(AccountNumber) -> identity::Op; 2] = [
        |account| identity::Op::Revoke { account },
        |account| identity::Op::SetScript {
            account,
            script: None,
        },
    ];
    for ends in ways {
        let (chain, own) = a_talk_with_the_second_computer();
        let since = is_told(&chain, OTHER, 1).unwrap();
        manages(&chain, &ends(own.agent));
        assert_eq!(due(&chain, OTHER, &own, since), None);
        assert!(!is_held(&chain, &own));
    }
}

#[test]
fn a_talk_that_goes_to_another_computer_is_told_there_and_the_first_lets_go() {
    let (chain, own) = a_talk_with_the_second_computer();
    let since = is_told(&chain, OTHER, 1).unwrap();
    passes_a_block(&chain);
    let first = on_attempt(&chain, 1, answered(&own));
    node_says(&chain, OTHER, &first).unwrap();
    asks(&chain, own.clone());
    passes_a_block(&chain);
    node_says(&chain, OTHER, &unsent(&chain, 2, true)).unwrap();
    assert_eq!(stands(&chain, &own), (NODE.to_vec(), false));
    assert!(!is_held(&chain, &own), "an app has to tell the first");

    passes_a_block(&chain);
    let then = is_told(&chain, NODE, 2).unwrap();
    assert_eq!(stands(&chain, &own), (NODE.to_vec(), true));
    assert_eq!(due(&chain, OTHER, &own, since), None);
    assert_eq!(due(&chain, NODE, &own, then).unwrap().len(), 1);
    assert!(is_held(&chain, &own));
}

#[test]
fn a_round_that_a_computer_lost_ends_for_whoever_asked_it_and_is_given_to_no_other() {
    let (chain, own) = a_talk_with_the_second_computer();
    let lost = Answer::Lost("the computer started again".into());
    let lost = Report::Answer(lost, evidence(Use::Unconfirmed));
    let before = answers(&chain, HARNESS).len();
    node_says(&chain, OTHER, &on_attempt(&chain, 1, lost)).unwrap();
    assert_eq!(rounds(&chain, own.person), []);
    assert!(pending(&chain, NODE).is_empty() & pending(&chain, OTHER).is_empty());
    assert_eq!(answers(&chain, HARNESS).len(), before + 1);
}
