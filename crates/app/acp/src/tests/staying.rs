//! The command that stays open for a talk, from the turn that starts it to what ends it.
use subscriber_trait::Announcement;
use subscriptions_trait::Announced;

use super::*;

/// Ada's world, where programs hear of each other.
fn world() -> World {
    where_hearing_is_by(subscriptions::PROGRAM)
}

fn where_hearing_is_by(program: &str) -> World {
    let roles = MockHost::roles_and(with_approvals(), subscriptions_trait::NAME, program);
    let world = founded(roles);
    approves(&world.chain, NODE, CODER, Some([9; 32]));
    world
}

impl World {
    /// The turn is answered, and its command waits for the next.
    fn rests(&self, id: u64) -> Result<(), Error> {
        let stays_open = Op::StaysOpen {
            id,
            last: vec![event(id, 1, "over")],
            events: 2,
            answer: abi::encode(&answered()),
            kept: b"where it stands".to_vec(),
        };
        self.says(NODE, &stays_open)
    }

    fn open_on(&self, node: [u8; 32]) -> Vec<StandsOpen> {
        let asked = Query::Open {
            node: node.to_vec(),
            page: PageRequest::first(10),
        };
        let Reply::Open(open) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Open answers what stands open");
        };
        open.items.iter().map(|open| open.read().unwrap()).collect()
    }

    /// Each open command's first turn, and the turn that goes on in it.
    fn open(&self) -> Vec<(u64, Option<u64>)> {
        let open = self.open_on(NODE).into_iter();
        open.map(|open| (open.started_by, open.turn)).collect()
    }

    fn stopping(&self) -> Vec<(Vec<u8>, u64)> {
        STOPPING.all(&self.reads()).unwrap()
    }

    /// Whoever asks for the turns says that a talk of the agent is over.
    fn says_it_is_over(&self, talk: &str) {
        let agent = self.agent.to_string();
        let address = ducklink::path(HARNESS, &["talks", &agent]).unwrap();
        let over = Announced {
            addresses: vec![address],
            kind: "talk-over".into(),
            by: None,
            text: String::new(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: abi::encode(&talk.to_owned()),
        };
        let says = Fake::Announces(over);
        self.chain.submit(by(OWNER_KEY), HARNESS, &says).unwrap();
    }

    /// A program that asked for no turn of the talk says so at its own address, and acp hears it.
    fn another_says_it_is_over(&self, talk: &str) {
        let agent = self.agent.to_string();
        let heard = subscriber_trait::Op::Heard(Announcement {
            n: 1,
            addresses: vec![ducklink::path("lin/orchard", &["talks", &agent]).unwrap()],
            kind: "talk-over".into(),
            by: None,
            height: 1,
            text: String::new(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: abi::encode(&talk.to_owned()),
        });
        let role = Origin::Program(subscriptions::PROGRAM.into());
        let heard = Sealed::of::<subscriber_trait::Op>(&heard);
        self.chain.submit(role, PROGRAM, &heard).unwrap();
    }

    fn closing_ends(&self) -> Option<bool> {
        let asked = provider::Query::Of {
            provider: PROGRAM.into(),
            asker: Some(self.agent),
        };
        let asked = Sealed::of::<provider::Op>(&asked);
        let reply = self.chain.query(PROGRAM, &asked).unwrap();
        let provider::Reply::Provider(Some(provider)) = reply else {
            panic!("acp knows what it is asked after: {reply:?}");
        };
        provider.read().unwrap().closing_ends.0
    }
}

#[test]
fn a_command_goes_from_one_turn_of_a_talk_to_the_next_until_one_ends_it() {
    let world = world();
    let first = world.begun();
    assert_eq!(world.open(), [(first, Some(first))]);
    world.rests(first).unwrap();
    assert_eq!(world.stage(first), None);
    let answer: Response = abi::decode(&world.answers().pop().unwrap().unwrap()).unwrap();
    assert_eq!(answer.status, 200);
    let since = world.open_on(NODE).pop().unwrap();
    assert_eq!((since.started_by, since.turn), (first, None));
    assert_eq!((since.agent, since.talk.as_str()), (world.agent, TALK));
    assert!(since.goes_on);
    let next = world.begun();
    assert_eq!(world.open(), [(first, Some(next))]);
    assert_eq!(world.open_on(NODE)[0].since, since.since);
    assert_eq!(world.rests(first).unwrap_err().code, code::NOT_FOUND);
    world.ends(next, None).unwrap();
    assert_eq!(world.open(), [], "its computer ended it before it said so");
    assert_eq!(world.stopping(), []);
}

#[test]
fn a_turn_that_is_taken_back_has_the_command_stopped_that_it_went_on_in_and_no_other() {
    let world = world();
    let first = world.begun();
    world.rests(first).unwrap();
    let not_begun = world.asks_for_a_turn();
    world.withdraws();
    assert_eq!(world.stopping(), [(NODE.to_vec(), not_begun)]);
    assert_eq!(world.open(), [(first, None)], "that was told nothing of it");
    let stopped = Op::Stopped { id: not_begun };
    world.says(NODE, &stopped).unwrap();
    world.begun();
    world.withdraws();
    assert_eq!(world.stopping(), [(NODE.to_vec(), first)]);
    assert_eq!(world.open(), []);
}

#[test]
fn a_command_that_ended_while_it_waited_stands_open_no_more() {
    let world = world();
    let first = world.begun();
    let stopped = Op::Stopped { id: first };
    world.says(NODE, &stopped).unwrap();
    assert_eq!(
        world.open(),
        [(first, Some(first))],
        "a turn says its own end"
    );
    world.rests(first).unwrap();
    world.says(SPARE, &stopped).unwrap();
    assert_eq!(world.open(), [(first, None)], "it runs on another computer");
    world.says(NODE, &stopped).unwrap();
    assert_eq!(world.open(), []);
}

#[test]
fn a_talk_has_one_turn_at_a_time_and_another_talk_its_own_command() {
    let world = world();
    let first = world.begun();
    let beside = world.asks_for_a_turn();
    assert_eq!(world.begins(beside).unwrap_err().code, code::WRONG_STATE);
    let kitchen = Talk {
        name: KITCHEN.into(),
        session: "s-2".into(),
    };
    let began = Op::Began {
        id: beside,
        talk: kitchen,
    };
    world.says(NODE, &began).unwrap();
    assert_eq!(world.open(), [(first, Some(first)), (beside, Some(beside))]);
}

#[test]
fn a_talk_that_is_over_has_its_command_stopped_unless_a_turn_goes_on_in_it() {
    let world = world();
    let first = world.begun();
    world.says_it_is_over(TALK);
    assert_eq!(world.open(), [(first, Some(first))], "it goes on after all");
    world.rests(first).unwrap();
    world.says_it_is_over(KITCHEN);
    assert_eq!(world.open(), [(first, None)]);
    let next = world.asks_for_a_turn();
    world.says_it_is_over(TALK);
    assert_eq!(world.stopping(), [(NODE.to_vec(), first)]);
    assert!(!world.open_on(NODE)[0].goes_on);
    let goes_on_in_it = world.begins(next);
    assert_eq!(goes_on_in_it.unwrap_err().code, code::WRONG_STATE);
    world.says(NODE, &Op::Stopped { id: first }).unwrap();
    assert_eq!((world.open(), world.stopping()), (vec![], vec![]));
    world.begins(next).unwrap();
    assert_eq!(world.open(), [(next, Some(next))]);
}

#[test]
fn only_who_asked_for_a_talks_turns_says_that_it_is_over() {
    let world = world();
    let first = world.begun();
    world.rests(first).unwrap();
    world.another_says_it_is_over(TALK);
    assert_eq!(
        (world.open(), world.stopping()),
        (vec![(first, None)], vec![])
    );
    assert!(world.open_on(NODE)[0].goes_on);
    world.says_it_is_over(TALK);
    assert_eq!(world.stopping(), [(NODE.to_vec(), first)]);
}

#[test]
fn a_turn_begins_also_where_acp_may_not_hear_that_its_talk_is_over() {
    let world = where_hearing_is_by("blobs");
    let first = world.begun();
    world.rests(first).unwrap();
    assert_eq!(world.open(), [(first, None)]);
}

#[test]
fn closing_a_conversation_ends_a_command_only_where_programs_hear_of_each_other() {
    assert_eq!(world().closing_ends(), Some(true));
    assert_eq!(super::world().closing_ends(), Some(false));
}

#[test]
fn a_command_whose_agent_may_run_by_it_no_more_does_not_stay_open() {
    let world = world();
    let first = world.begun();
    takes_back(&world.chain, NODE, CODER);
    assert!(!world.open_on(NODE)[0].goes_on);
    world.rests(first).unwrap();
    assert_eq!(world.open(), []);
    assert_eq!(world.stopping(), [(NODE.to_vec(), first)]);
}

#[test]
fn a_talk_that_goes_on_elsewhere_leaves_no_command_where_it_was() {
    let world = world();
    let first = world.begun();
    world.rests(first).unwrap();
    takes_back(&world.chain, NODE, CODER);
    approves(&world.chain, SPARE, CODER, Some([9; 32]));
    let next = world.asks_by(PROGRAM);
    world.takes(SPARE, next).unwrap();
    world.a_block_later();
    world.begins_on(SPARE, next).unwrap();
    assert_eq!(world.open(), []);
    assert_eq!(world.stopping(), [(NODE.to_vec(), first)]);
    assert_eq!(world.open_on(SPARE)[0].turn, Some(next));
}

#[test]
fn nothing_stands_open_on_a_computer_that_runs_acp_no_more() {
    let world = world();
    let first = world.begun();
    world.rests(first).unwrap();
    let unplace = halo::Op::Unplace { id: 0 };
    let unplaced = world.chain.submit(by(OWNER_KEY), halo::PROGRAM, &unplace);
    unplaced.unwrap();
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    world.chain.submit(by(OTHER_KEY), PROGRAM, &lost).unwrap();
    assert_eq!(world.open(), []);
}
