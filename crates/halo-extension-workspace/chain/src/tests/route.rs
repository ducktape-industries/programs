//! RouteTo on a MockChain: harness's call for an agent goes to the one placed node whose halo terms take
//! its want and the agent, on a machine granting its tool, or waits queued for one of several to claim,
//! and its answer names that node; a claim by a node they do not take, or a call not made by the
//! program the agent's script calls (a fake harness seated as "harness"), is refused.
use ::program::{Env, Error, MockChain, MockHost, Origin, code};
use abi::carrier::{self, halo as carried};

use ::identity;

use super::{AccountNumber, Answers, Blobs, Fake, HARNESS, Harness, OTHER_KEY, OWNER_KEY, user};
use crate::*;

pub(super) const NODE_A: [u8; 32] = [7; 32];
pub(super) const NODE_B: [u8; 32] = [8; 32];
pub(super) struct World {
    pub(super) chain: MockChain,
    pub(super) placed: [halo::PlacementId; 2],
}

pub(super) fn by_the_vote(chain: &MockChain, op: &halo::Op) {
    let vote = Origin::Program("valset".into());
    chain.submit(vote, halo::PROGRAM, op).unwrap();
}

fn listed(chain: &MockChain, node: &[u8], owner: AccountNumber) {
    let register = halo::Op::Register { owner };
    chain
        .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: node.to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &claim)
        .unwrap();
    let ruled = [
        halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        },
        halo::Op::Allow {
            node: node.to_vec(),
            grants: halo::Capability::ALL.to_vec(),
        },
    ];
    for op in ruled {
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &op)
            .unwrap();
    }
}

fn described(chain: &MockChain, node: &[u8], accepts: Vec<halo::Capability>) {
    let store = chain.host(halo::PROGRAM);
    let env = Env {
        origin: Origin::Signed(node.to_vec()),
        ..MockHost::env(halo::PROGRAM)
    };
    let act = carrier::Act::Halo(carried::Act::Describe { accepts });
    store
        .attempt(|| halo::Halo::carrier(&store.exec(env), act))
        .unwrap();
}

pub(super) fn world() -> World {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat_awaiting::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<Blobs>("blobs");
    chain.seat::<programs_contract::mock::Rostered>(programs_contract::PROGRAM);
    chain.seat_awaiting::<Workspace>(PROGRAM);
    chain.seat_awaiting::<Harness>(HARNESS);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    let owner = user(&chain, OWNER_KEY, "Owner");
    user(&chain, OTHER_KEY, "Other");
    for program in [HARNESS, "valset"] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        chain
            .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
            .unwrap();
    }
    listed(&chain, &NODE_A, owner);
    listed(&chain, &NODE_B, owner);
    let screened = vec![halo::Capability::Shell, halo::Capability::Screen];
    described(&chain, &NODE_B, screened);
    let granted = halo::Op::Grants {
        program: PROGRAM.into(),
        grants: Some(halo::Grants {
            grants: vec![halo::Capability::Shell],
            targets: Vec::new(),
        }),
    };
    by_the_vote(&chain, &granted);
    let optional = halo::Op::Optional {
        program: PROGRAM.into(),
        grants: vec![halo::Capability::Screen],
    };
    by_the_vote(&chain, &optional);
    for node in [NODE_A, NODE_B] {
        let lets = halo::Op::AllowProgram {
            node: node.to_vec(),
            program: PROGRAM.into(),
            add: vec![halo::Capability::Shell, halo::Capability::Screen],
            remove: Vec::new(),
        };
        let its_owner = Origin::Signed(OWNER_KEY.to_vec());
        chain.submit(its_owner, halo::PROGRAM, &lets).unwrap();
        let place = halo::Op::PlaceOn {
            node: node.to_vec(),
            program: PROGRAM.into(),
            folder: None,
        };
        by_the_vote(&chain, &place);
    }
    World {
        chain,
        placed: [0, 1],
    }
}

pub(super) fn agent(chain: &MockChain, name: &str) -> AccountNumber {
    agent_of(chain, OTHER_KEY, name)
}

pub(super) fn agent_of(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let manager = Origin::Signed(key.to_vec());
    let create = identity::Op::CreateAgent { name: name.into() };
    let made = chain
        .submit(manager.clone(), identity::PROGRAM, &create)
        .unwrap();
    let agent: AccountNumber = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: HARNESS.into(),
            config: format!("/{name}.md"),
        }),
    };
    chain.submit(manager, identity::PROGRAM, &script).unwrap();
    agent
}

pub(super) fn terms(
    chain: &MockChain,
    id: halo::PlacementId,
    labels: &[&str],
    callers: Option<Vec<AccountNumber>>,
) {
    let terms = halo::Terms {
        labels: labels.iter().map(|label| label.to_string()).collect(),
        reserved: false,
        callers,
    };
    let ruled = halo::Op::Terms {
        id,
        terms: Some(terms),
    };
    by_the_vote(chain, &ruled);
}

pub(super) fn read() -> Tool {
    Tool::Read {
        path: "notes.md".into(),
        offset: None,
        limit: None,
        pages: None,
    }
}

pub(super) fn click() -> Tool {
    Tool::Click {
        x: 4,
        y: 9,
        width: 800,
        height: 600,
        button: None,
        count: None,
    }
}

fn wanting(labels: &[&str], tool: Tool) -> Op {
    let want = Want {
        labels: labels.iter().map(|label| label.to_string()).collect(),
    };
    Op::RouteTo {
        node: None,
        want,
        call: ToolCall { tool, every: None },
        delivery: Delivery::Whole,
        wait: None,
        carry: None,
    }
}

pub(super) fn through_harness(chain: &MockChain, agent: AccountNumber, op: Op) {
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAs(agent, Box::new(op)),
        )
        .unwrap();
}

pub(super) fn claimed(chain: &MockChain, node: &[u8], id: u64) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(node.to_vec()), PROGRAM, &Op::Claim { id })
}

pub(super) fn pending(chain: &MockChain, node: &[u8]) -> Vec<Row> {
    let query = Query::Pending {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Pending(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Pending answers a page")
    };
    page.items
}

#[test]
fn a_routed_call_waits_queued_until_a_node_that_takes_it_claims_it_and_its_answer_names_that_node()
{
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, wanting(&[], read()));
    assert!(pending(&chain, &NODE_A).is_empty());
    assert!(pending(&chain, &NODE_B).is_empty());
    claimed(&chain, &NODE_B, 1).unwrap();
    assert!(pending(&chain, &NODE_A).is_empty());
    let [row] = pending(&chain, &NODE_B).try_into().unwrap();
    assert_eq!(row.requester, HARNESS);
    let Calling { agent, call } = abi::decode(&row.ask).unwrap();
    assert_eq!(agent, scout);
    assert_eq!(
        call,
        ToolCall {
            tool: read(),
            every: None
        }
    );
    let again = claimed(&chain, &NODE_A, row.id).unwrap_err();
    assert_eq!(again.code, code::NOT_FOUND);
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    assert!(answers.is_empty());
    let done = Response {
        status: 200,
        headers: vec![("content-type".into(), "text/plain".into())],
        body: b"notes".to_vec(),
    };
    let answer = Op::Answer {
        id: row.id,
        answer: Answer::Output(abi::encode(&done)),
    };
    chain.at(2, 0);
    chain
        .submit(Origin::Signed(NODE_B.to_vec()), PROGRAM, &answer)
        .unwrap();
    let [answered]: [_; 1] = chain
        .query::<_, Answers>(HARNESS, &())
        .unwrap()
        .try_into()
        .unwrap();
    let Answered { node, output } = abi::decode(&answered.unwrap()).unwrap();
    assert_eq!(node, NODE_B.to_vec());
    assert_eq!(abi::decode::<Response>(&output).unwrap(), done);
    assert!(pending(&chain, &NODE_B).is_empty());
}

#[test]
fn a_call_only_one_nodes_terms_carry_is_that_nodes_at_once_with_no_claim() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    terms(&chain, placed[1], &["host=b", "mac"], None);
    through_harness(&chain, scout, wanting(&["host=b"], read()));
    assert!(pending(&chain, &NODE_A).is_empty());
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
    for node in [NODE_A, NODE_B] {
        let unqueued = claimed(&chain, &node, 1).unwrap_err();
        assert_eq!(unqueued.code, code::NOT_FOUND, "{}", unqueued.message);
    }
    through_harness(&chain, scout, wanting(&["host=b", "linux"], read()));
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    let unoffered = answers.last().unwrap().clone().unwrap_err();
    assert_eq!(unoffered.code, code::WRONG_STATE, "{}", unoffered.message);
    assert!(unoffered.message.contains("linux"), "{}", unoffered.message);
    assert!(claimed(&chain, &NODE_B, 2).is_err());
    assert!(pending(&chain, &NODE_A).is_empty());
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
}

#[test]
fn a_tool_only_one_machine_grants_goes_to_its_node_and_one_no_machine_grants_is_refused() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    let shot = Tool::Screenshot { longest: None };
    through_harness(&chain, scout, wanting(&[], shot.clone()));
    let [row] = pending(&chain, &NODE_B).try_into().unwrap();
    let Calling { call, .. } = abi::decode(&row.ask).unwrap();
    assert_eq!(call.tool, shot);
    through_harness(&chain, scout, wanting(&[], click()));
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    let input = answers.last().unwrap().clone().unwrap_err();
    assert_eq!(input.code, code::WRONG_STATE, "{}", input.message);
    assert!(input.message.contains("input"), "{}", input.message);
    assert!(claimed(&chain, &NODE_B, 2).is_err());
    assert!(pending(&chain, &NODE_A).is_empty());
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
}

#[test]
fn terms_that_name_callers_give_a_node_only_their_agents_calls() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    let rover = agent(&chain, "rover");
    for id in placed {
        terms(&chain, id, &[], Some(vec![rover]));
    }
    through_harness(&chain, scout, wanting(&[], read()));
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    let untaken = answers.last().unwrap().clone().unwrap_err();
    let named = format!("account {scout}");
    assert!(untaken.message.contains(&named), "{}", untaken.message);
    terms(&chain, placed[1], &[], Some(vec![scout]));
    through_harness(&chain, scout, wanting(&[], read()));
    assert!(pending(&chain, &NODE_A).is_empty());
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
    through_harness(&chain, rover, wanting(&[], read()));
    assert_eq!(pending(&chain, &NODE_A).len(), 1);
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
}

#[test]
fn a_node_whose_terms_moved_while_a_call_waited_does_not_claim_it() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    let rover = agent(&chain, "rover");
    through_harness(&chain, scout, wanting(&[], read()));
    terms(&chain, placed[0], &[], Some(vec![rover]));
    let moved = claimed(&chain, &NODE_A, 1).unwrap_err();
    assert_eq!(moved.code, code::WRONG_STATE, "{}", moved.message);
    claimed(&chain, &NODE_B, 1).unwrap();
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
}

#[test]
fn a_key_without_a_workspace_placement_claims_nothing() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, wanting(&[], read()));
    let unplaced = claimed(&chain, OTHER_KEY, 1).unwrap_err();
    assert_eq!(unplaced.code, code::NOT_FOUND);
    claimed(&chain, &NODE_A, 1).unwrap();
}

#[test]
fn a_routed_call_not_made_through_harness_is_refused() {
    let World { chain, .. } = world();
    let direct = chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            PROGRAM,
            &wanting(&[], read()),
        )
        .unwrap_err();
    assert_eq!(direct.code, code::UNAUTHORIZED);
    for way in ["RouteTo with delivery whole", "tool file"] {
        assert!(direct.message.contains(way), "{direct}");
    }
    let unqueued = claimed(&chain, &NODE_A, 1).unwrap_err();
    assert_eq!(unqueued.code, code::NOT_FOUND);
}

#[test]
fn a_routed_call_its_runner_makes_as_itself_rather_than_as_an_agent_is_refused() {
    let World { chain, .. } = world();
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAsItself(Box::new(wanting(&[], read()))),
        )
        .unwrap();
    let [answer]: [_; 1] = chain
        .query::<_, Answers>(HARNESS, &())
        .unwrap()
        .try_into()
        .unwrap();
    let refused = answer.unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let unqueued = claimed(&chain, &NODE_A, 1).unwrap_err();
    assert_eq!(unqueued.code, code::NOT_FOUND);
}

#[test]
fn harness_waits_on_a_routed_call_again_and_hears_how_it_ends() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    let delivery = Delivery::Events {
        deliver: b"heard".to_vec(),
    };
    let routed = Op::RouteTo {
        node: None,
        want: Want { labels: Vec::new() },
        call: ToolCall {
            tool: read(),
            every: None,
        },
        delivery: delivery.clone(),
        wait: None,
        carry: None,
    };
    through_harness(&chain, scout, routed);
    claimed(&chain, &NODE_B, 1).unwrap();
    through_harness(&chain, scout, Op::Rejoin { delivery });
    let [waited_before]: [_; 1] = chain
        .query::<_, Answers>(HARNESS, &())
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(
        waited_before.unwrap_err().code.as_str(),
        halo_queue::REJOINED,
        "the run that waited before hears it was rejoined"
    );
    chain.at(2, 0);
    let lost = Op::Answer {
        id: 1,
        answer: Answer::Lost("the node restarted".into()),
    };
    chain
        .submit(Origin::Signed(NODE_B.to_vec()), PROGRAM, &lost)
        .unwrap();
    let [_, ended]: [_; 2] = chain
        .query::<_, Answers>(HARNESS, &())
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(
        ended.unwrap_err().code.as_str(),
        halo_queue::NODE_LOST,
        "the rejoining run hears the call end with no reply"
    );
    assert!(pending(&chain, &NODE_B).is_empty());
}

fn carrying(tool: Tool, delivery: Delivery) -> Op {
    Op::RouteTo {
        node: None,
        want: Want { labels: Vec::new() },
        call: ToolCall { tool, every: None },
        delivery,
        wait: None,
        carry: Some(vec![super::CARRIED]),
    }
}

fn head() -> CarriedRequest {
    CarriedRequest::Query("\"head\"".into())
}

fn acted(chain: &MockChain, node: &[u8], id: u64) -> Result<Vec<u8>, Error> {
    let act = Op::Act {
        id,
        program: "files".into(),
        request: head(),
        ask: "00112233445566778899aabbccddeeff".into(),
    };
    chain.submit(Origin::Signed(node.to_vec()), PROGRAM, &act)
}

#[test]
fn a_call_routed_with_a_carry_hands_its_nodes_acts_to_harness_until_it_ends() {
    let streamed = Delivery::Events {
        deliver: b"heard".to_vec(),
    };
    for delivery in [Delivery::Whole, streamed] {
        let World { chain, .. } = world();
        let scout = agent(&chain, "scout");
        through_harness(&chain, scout, carrying(read(), delivery));
        claimed(&chain, &NODE_B, 1).unwrap();
        chain.at(2, 0);
        let other = acted(&chain, &NODE_A, 1).unwrap_err();
        assert_eq!(other.code, code::UNAUTHORIZED, "{}", other.message);
        let answer: CarriedAnswer = abi::decode(&acted(&chain, &NODE_B, 1).unwrap()).unwrap();
        let said = format!("1 {scout} files {:?}", head());
        assert_eq!(answer, CarriedAnswer::Answered(said));
        let done = Op::Answer {
            id: 1,
            answer: Answer::Output(Vec::new()),
        };
        chain
            .submit(Origin::Signed(NODE_B.to_vec()), PROGRAM, &done)
            .unwrap();
        let ended = acted(&chain, &NODE_B, 1).unwrap_err();
        assert_eq!(ended.code, code::NOT_FOUND, "{}", ended.message);
    }
}

#[test]
fn an_act_starts_the_wait_its_call_named_again() {
    const WAIT: u64 = 10;
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    let mut asked = carrying(read(), Delivery::Whole);
    if let Op::RouteTo { wait, .. } = &mut asked {
        *wait = Some(WAIT);
    }
    through_harness(&chain, scout, asked);
    claimed(&chain, &NODE_B, 1).unwrap();
    chain.at(WAIT, 0);
    acted(&chain, &NODE_B, 1).unwrap();
    chain.at(WAIT + 2, 0);
    assert_eq!(
        pending(&chain, &NODE_B).len(),
        1,
        "a node that acts under a call is alive, so the call outlives its first wait"
    );
    chain.at(WAIT + WAIT + 1, 0);
    assert!(pending(&chain, &NODE_B).is_empty());
}

#[test]
fn a_call_routed_without_a_carry_takes_no_act() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, wanting(&[], read()));
    claimed(&chain, &NODE_B, 1).unwrap();
    chain.at(2, 0);
    let refused = acted(&chain, &NODE_B, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{}", refused.message);
    assert!(
        refused.message.contains("routed without a carry"),
        "{}",
        refused.message
    );
}

fn asking() -> Op {
    Op::RouteAsking {
        node: Some(NODE_B.to_vec()),
        want: Want::default(),
        call: ToolCall {
            tool: bash(false),
            every: None,
        },
        delivery: Delivery::Whole,
        wait: None,
        carry: Some(vec![super::CARRIED]),
        reads: Some(vec![7]),
    }
}

fn reads_kept(chain: &MockChain) -> Option<Vec<u8>> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    READS.get(&ctx, &1).unwrap()
}

#[test]
fn a_call_sent_on_for_whoever_wrote_it_asks_its_caller_nothing_and_answers_it() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    let sent_on = Fake::SendOnAs(scout, Box::new(asking()));
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), HARNESS, &sent_on)
        .unwrap();
    assert_eq!(reads_kept(&chain), None);
    chain.at(2, 0);
    let refused = acted(&chain, &NODE_B, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "{}", refused.message);
    let done = Op::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    chain
        .submit(Origin::Signed(NODE_B.to_vec()), PROGRAM, &done)
        .unwrap();
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    let [answered] = answers.try_into().unwrap();
    assert!(answered.is_ok(), "{answered:?}");
}

#[test]
fn the_reads_a_call_is_routed_with_are_kept_for_its_node_until_the_call_ends() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, asking());
    assert_eq!(reads_kept(&chain), Some(vec![7]));
    chain.at(2, 0);
    let answer: CarriedAnswer = abi::decode(&acted(&chain, &NODE_B, 1).unwrap()).unwrap();
    let said = format!("1 {scout} files {:?}", head());
    assert_eq!(answer, CarriedAnswer::Answered(said), "its carry stands");
    let done = Op::Answer {
        id: 1,
        answer: Answer::Output(Vec::new()),
    };
    chain
        .submit(Origin::Signed(NODE_B.to_vec()), PROGRAM, &done)
        .unwrap();
    assert_eq!(reads_kept(&chain), None);
}

pub(super) fn streamed(tool: Tool, seq: u8) -> Op {
    Op::RouteTo {
        node: None,
        want: Want { labels: Vec::new() },
        call: ToolCall { tool, every: None },
        delivery: delivered(seq),
        wait: None,
        carry: None,
    }
}

fn delivered(seq: u8) -> Delivery {
    Delivery::Events {
        deliver: vec![b'h', seq],
    }
}

pub(super) fn bash(background: bool) -> Tool {
    Tool::Bash {
        command: "cargo test".into(),
        background,
    }
}

pub(super) fn to_stop(chain: &MockChain) -> Vec<u64> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let kept = STOPPING.scan(&ctx, STOPPING.prefix_of(&())).unwrap();
    kept.into_iter().map(|((_, call, _), _)| call).collect()
}

pub(super) fn codes(chain: &MockChain) -> Vec<String> {
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    (answers.into_iter())
        .filter_map(|answer| answer.err())
        .map(|refused| refused.code.as_str().to_owned())
        .collect()
}

#[test]
fn a_streamed_call_harness_takes_no_word_of_goes_on_and_ends() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, streamed(read(), 1));
    claimed(&chain, &NODE_B, 1).unwrap();
    chain.at(2, 0);
    let from_its_node = |op: &Op| chain.submit(Origin::Signed(NODE_B.to_vec()), PROGRAM, op);
    let said = Event {
        id: 1,
        seq: 0,
        data: b"said".to_vec(),
    };
    from_its_node(&Op::Events(vec![said])).unwrap();
    let end = Op::End {
        id: 1,
        events: 1,
        end: End::Complete(Vec::new()),
    };
    from_its_node(&end).unwrap();
    assert!(pending(&chain, &NODE_B).is_empty());
    let [ended]: [_; 1] = chain
        .query::<_, Answers>(HARNESS, &())
        .unwrap()
        .try_into()
        .unwrap();
    ended.unwrap();
}

#[test]
fn a_call_that_names_no_wait_is_open_a_thousand_blocks_on_unclaimed_and_a_thousand_more_claimed() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, streamed(bash(false), 1));
    chain.at(1_001, 0);
    claimed(&chain, &NODE_A, 1).unwrap();
    chain.at(2_001, 0);
    assert!(chain.query::<_, Answers>(HARNESS, &()).unwrap().is_empty());
    let done = Op::Answer {
        id: 1,
        answer: Answer::Output(b"done".to_vec()),
    };
    chain
        .submit(Origin::Signed(NODE_A.to_vec()), PROGRAM, &done)
        .unwrap();
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    assert!(answers[0].is_ok());
    assert!(to_stop(&chain).is_empty(), "its node ended it");
}

#[test]
fn a_withdrawn_call_ends_for_harness_and_its_node_is_asked_to_stop_it_until_the_node_says_it_did() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    for (seq, background) in [(1, false), (2, true)] {
        through_harness(&chain, scout, streamed(bash(background), seq));
        claimed(&chain, &NODE_A, u64::from(seq)).unwrap();
    }
    through_harness(&chain, scout, streamed(bash(false), 3));
    assert!(to_stop(&chain).is_empty());
    let assigned = chain.env(PROGRAM).height;
    for seq in [1, 2, 3] {
        let delivery = delivered(seq);
        through_harness(&chain, scout, Op::Withdraw { delivery });
    }
    assert_eq!(
        to_stop(&chain),
        [1, 2],
        "a background command ends with its call, and an unclaimed one never started"
    );
    let withdrawn = halo_queue::WITHDRAWN.to_owned();
    assert_eq!(codes(&chain), vec![withdrawn; 3]);
    let gone = claimed(&chain, &NODE_A, 3).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    let stopped = Op::Stopped { call: 1, assigned };
    let says = |node: [u8; 32]| chain.submit(Origin::Signed(node.to_vec()), PROGRAM, &stopped);
    says(NODE_B).unwrap();
    assert_eq!(
        to_stop(&chain),
        [1, 2],
        "another node's word is not its own"
    );
    says(NODE_A).unwrap();
    assert_eq!(to_stop(&chain), [2]);
}

pub(super) fn to_node(node: Option<[u8; 32]>, tool: Tool, seq: u8) -> Op {
    Op::RouteTo {
        node: node.map(Vec::from),
        want: Want::default(),
        call: ToolCall { tool, every: None },
        delivery: delivered(seq),
        wait: None,
        carry: Some(vec![super::CARRIED]),
    }
}

#[test]
fn a_call_that_names_its_node_is_that_nodes_at_once_and_refused_when_it_takes_none() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, to_node(Some(NODE_B), read(), 1));
    assert!(pending(&chain, &NODE_A).is_empty());
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let nothing_opened = Reach::Confined { opened: Vec::new() };
    let runs_as = RUNS_AS.get(&ctx, &1).unwrap();
    assert_eq!(runs_as, Some(nothing_opened), "kept as it is handed over");
    through_harness(&chain, scout, to_node(None, read(), 2));
    claimed(&chain, &NODE_A, 2).unwrap();
    terms(&chain, placed[1], &[], Some(vec![scout + 1]));
    through_harness(&chain, scout, to_node(Some(NODE_B), read(), 3));
    assert_eq!(codes(&chain), [code::WRONG_STATE], "node A takes it, B not");
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    let refused = answers.last().unwrap().clone().unwrap_err();
    let slot = placed[1];
    let opens = format!("halo's ChangeTerms of slot {slot} adding account {scout} to its callers");
    assert!(refused.message.contains(&opens), "{refused}");
    let as_sent = format!(r#"{{"change_terms":{{"id":{slot},"add_callers":[{scout}],"#);
    assert!(refused.message.contains(&as_sent), "{refused}");
}

#[test]
fn stop_goes_to_the_node_its_command_runs_on_and_ends_no_other_agents_or_ended_one() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    let other = agent(&chain, "other");
    through_harness(&chain, scout, to_node(None, bash(true), 1));
    claimed(&chain, &NODE_B, 1).unwrap();
    through_harness(&chain, other, to_node(None, Tool::Stop { id: 1 }, 2));
    through_harness(&chain, scout, to_node(None, Tool::Stop { id: 9 }, 3));
    assert_eq!(codes(&chain), [code::NOT_FOUND, code::NOT_FOUND]);
    through_harness(&chain, scout, to_node(None, Tool::Stop { id: 1 }, 4));
    assert!(pending(&chain, &NODE_A).is_empty());
    assert_eq!(
        pending(&chain, &NODE_B).len(),
        2,
        "the command and its stop"
    );
}

#[test]
fn what_a_node_was_asked_to_stop_goes_with_the_node() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    placed_code(&chain, &Op::Hear);
    through_harness(&chain, scout, streamed(bash(false), 1));
    claimed(&chain, &NODE_A, 1).unwrap();
    let delivery = delivered(1);
    through_harness(&chain, scout, Op::Withdraw { delivery });
    let env = chain.env(PROGRAM);
    terms(&chain, placed[0], &["host=a"], None);
    chain.at(env.height + 3, env.time);
    assert_eq!(to_stop(&chain), [1], "a node that keeps its slot stops it");
    by_the_vote(&chain, &halo::Op::Unplace { id: placed[0] });
    chain.at(env.height + 6, env.time);
    assert!(to_stop(&chain).is_empty());
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert_eq!(RUNS_AS.get(&ctx, &1).unwrap(), None);
}

#[test]
fn a_queued_call_is_refused_once_the_last_slot_stops_taking_it_with_its_nodes_asleep() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    placed_code(&chain, &Op::Hear);
    for slot in placed {
        terms(&chain, slot, &["host=a"], None);
    }
    through_harness(&chain, scout, on_a(1));
    let next = |chain: &MockChain| {
        let env = chain.env(PROGRAM);
        chain.at(env.height + 3, env.time);
    };
    terms(&chain, placed[0], &["host=c"], None);
    next(&chain);
    assert!(codes(&chain).is_empty(), "the other slot takes it still");
    terms(&chain, placed[1], &["host=c"], None);
    next(&chain);
    assert_eq!(codes(&chain), [code::WRONG_STATE]);
}

fn wanted(chain: &MockChain, id: u64) -> Option<Want> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    ROUTED.get(&ctx, &id).unwrap()
}

#[test]
fn a_call_that_names_its_node_names_the_label_of_its_own_an_owners_slot_asks_for() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    let own = halo::node_label(&NODE_B);
    let owners = halo::Terms {
        labels: vec![own.clone()],
        reserved: true,
        callers: Some(vec![scout]),
    };
    let ruled = halo::Op::Terms {
        id: placed[1],
        terms: Some(owners),
    };
    by_the_vote(&chain, &ruled);
    through_harness(&chain, scout, to_node(Some(NODE_B), read(), 1));
    assert_eq!(pending(&chain, &NODE_B).len(), 1);
    assert_eq!(wanted(&chain, 1), Some(Want { labels: vec![own] }));
}

#[test]
fn a_call_handed_to_its_only_node_keeps_its_want_for_that_node_to_judge_until_it_ends() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    terms(&chain, placed[0], &["host=a"], None);
    through_harness(&chain, scout, on_a(1));
    let want = Want {
        labels: vec!["host=a".into()],
    };
    assert_eq!(wanted(&chain, 1), Some(want));
    let delivery = delivered(1);
    through_harness(&chain, scout, Op::Withdraw { delivery });
    assert_eq!(wanted(&chain, 1), None);
}

fn placed_code(chain: &MockChain, op: &Op) -> Vec<u8> {
    let node = Origin::Signed(NODE_B.to_vec());
    chain.submit(node, PROGRAM, op).unwrap()
}

fn on_a(seq: u8) -> Op {
    Op::RouteTo {
        node: None,
        want: Want {
            labels: vec!["host=a".into()],
        },
        call: ToolCall {
            tool: bash(false),
            every: None,
        },
        delivery: delivered(seq),
        wait: None,
        carry: None,
    }
}

#[test]
fn halo_tells_workspace_of_a_node_that_stopped_running_it_and_its_waiting_calls_are_refused_too() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    placed_code(&chain, &Op::Hear);
    terms(&chain, placed[0], &["host=a"], None);
    through_harness(&chain, scout, on_a(1));
    terms(&chain, placed[1], &["host=a"], None);
    through_harness(&chain, scout, on_a(2));
    for id in placed {
        by_the_vote(&chain, &halo::Op::Unplace { id });
    }
    assert!(codes(&chain).is_empty(), "halo books it for the next block");
    let env = chain.env(PROGRAM);
    chain.at(env.height + 3, env.time);
    assert_eq!(codes(&chain), [halo_queue::NODE_LOST, code::WRONG_STATE]);
}

#[test]
fn a_node_that_leaves_loses_its_calls_and_a_queued_call_no_slot_takes_any_more_is_refused() {
    let World { chain, placed } = world();
    let scout = agent(&chain, "scout");
    terms(&chain, placed[0], &["host=a"], None);
    through_harness(&chain, scout, on_a(1));
    terms(&chain, placed[1], &["host=a"], None);
    through_harness(&chain, scout, on_a(2));
    through_harness(&chain, scout, streamed(bash(false), 3));
    terms(&chain, placed[1], &["host=b"], None);
    let lost = Op::Lost {
        node: NODE_A.to_vec(),
        limit: 10,
    };
    let unroutable = |after| Op::Unroutable { after, limit: 1 };
    placed_code(&chain, &lost);
    assert_eq!(
        placed_code(&chain, &unroutable(None)),
        abi::encode(&Some(2u64))
    );
    assert!(codes(&chain).is_empty(), "a slot takes each of them still");
    by_the_vote(&chain, &halo::Op::Unplace { id: placed[0] });
    assert_eq!(placed_code(&chain, &lost), abi::encode(&false));
    assert_eq!(codes(&chain), [halo_queue::NODE_LOST]);
    assert!(to_stop(&chain).is_empty());
    assert_eq!(
        placed_code(&chain, &unroutable(None)),
        abi::encode(&Some(2u64))
    );
    assert_eq!(codes(&chain), [halo_queue::NODE_LOST, code::WRONG_STATE]);
    assert_eq!(
        placed_code(&chain, &unroutable(Some(2))),
        abi::encode(&Some(3u64))
    );
    assert_eq!(
        placed_code(&chain, &unroutable(Some(3))),
        abi::encode(&None::<u64>)
    );
    claimed(&chain, &NODE_B, 3).unwrap();
}
