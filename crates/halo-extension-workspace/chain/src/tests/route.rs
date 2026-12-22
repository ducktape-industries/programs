//! Route on a MockChain: harness's call for an agent goes to the one placed node whose halo terms take
//! its want and the agent, on a machine granting its tool, or waits queued for one of several to claim,
//! and its answer names that node; a claim by a node they do not take, or a call not made by the
//! program the agent's script calls (a fake harness seated as "harness"), is refused.
use ::program::{Env, Error, MockChain, MockHost, Origin, code};
use abi::carrier::{self, halo as carried};

use ::identity;

use super::{AccountNumber, Answers, Blobs, Fake, HARNESS, Harness, OTHER_KEY, OWNER_KEY, user};
use crate::*;

pub(super) const NODE_A: [u8; 32] = [7; 32];
const NODE_B: [u8; 32] = [8; 32];
pub(super) struct World {
    pub(super) chain: MockChain,
    placed: [halo::PlacementId; 2],
}

fn by_the_vote(chain: &MockChain, op: &halo::Op) {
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
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<Blobs>("blobs");
    chain.seat::<programs_contract::mock::Rostered>(programs_contract::PROGRAM);
    chain.seat_awaiting::<Workspace>(PROGRAM);
    chain.seat_awaiting::<Harness>(HARNESS);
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

fn agent(chain: &MockChain, name: &str) -> AccountNumber {
    let manager = Origin::Signed(OTHER_KEY.to_vec());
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

fn terms(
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

fn read() -> Tool {
    Tool::Read {
        path: "notes.md".into(),
        offset: None,
        limit: None,
        pages: None,
    }
}

fn click() -> Tool {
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
    Op::Route {
        want,
        call: Call { tool, every: None },
        delivery: Delivery::Whole,
        wait: None,
    }
}

fn through_harness(chain: &MockChain, agent: AccountNumber, op: Op) {
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAs(agent, Box::new(op)),
        )
        .unwrap();
}

fn claimed(chain: &MockChain, node: &[u8], id: u64) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(node.to_vec()), PROGRAM, &Op::Claim { id })
}

fn pending(chain: &MockChain, node: &[u8]) -> Vec<Row> {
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
        Call {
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
    let routed = Op::Route {
        want: Want { labels: Vec::new() },
        call: Call {
            tool: read(),
            every: None,
        },
        delivery: delivery.clone(),
        wait: None,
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
    Op::RouteCarrying {
        want: Want { labels: Vec::new() },
        call: Call { tool, every: None },
        delivery,
        wait: None,
        carry: vec![super::CARRIED],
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
fn an_act_starts_its_calls_wait_again() {
    let World { chain, .. } = world();
    let scout = agent(&chain, "scout");
    through_harness(&chain, scout, carrying(read(), Delivery::Whole));
    claimed(&chain, &NODE_B, 1).unwrap();
    let wait = halo_queue::DEFAULT_WAIT;
    chain.at(wait, 0);
    acted(&chain, &NODE_B, 1).unwrap();
    chain.at(wait + 2, 0);
    assert_eq!(
        pending(&chain, &NODE_B).len(),
        1,
        "a node that acts under a call is alive, so the call outlives its first wait"
    );
    chain.at(wait + wait + 1, 0);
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
