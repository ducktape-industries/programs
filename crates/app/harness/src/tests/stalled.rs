//! A turn that ends on an open place its agent owns with nothing to wake it is reported to the
//! agent's manager once; one that hands the turn on, arms a wait, or ends where the place is
//! closed or someone else's is not.
use ::conversations::{Access, Hearing, Hooks, Level, Posting, Resource, Tags};
use ::program::Origin;
use borsh::{BorshDeserialize, BorshSerialize};
use store::Map;

use super::schedule::{answered, schemed, turn};
use super::*;
use crate::state::{REPORTS, THREADS};

const WORKS: &str = "works";
const KIND: &str = "work";
const OWNERS: Map<String, u64> = Map::new("owners/");
const FINISHED: store::Set<String> = store::Set::new("finished/");

struct Works;

#[derive(BorshSerialize, BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum WorksOp {
    Open { id: String, owner: u64 } = 0,
    Finish { id: String } = 1,
}

#[derive(BorshSerialize, BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum WorksQuery {
    Discussable { kind: String, id: String } = 0,
    Hearing { kind: String, id: String } = 1,
}

#[derive(BorshSerialize, BorshDeserialize, Debug)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
enum WorksReply {
    Discussable(Option<Access>) = 0,
    Hearing(Option<Hearing>) = 1,
}

impl ::program::Program for Works {
    const NAME: &'static str = WORKS;
    type Op = WorksOp;
    type Query = WorksQuery;
    type Reply = WorksReply;

    fn execute(ctx: &::program::ExecCtx, op: WorksOp) -> Result<(), ::program::Error> {
        match op {
            WorksOp::Open { id, owner } => OWNERS.put(ctx, &id, &owner),
            WorksOp::Finish { id } => FINISHED.insert(ctx, &id),
        }
        Ok(())
    }

    fn query(ctx: &::program::QueryCtx, query: WorksQuery) -> Result<WorksReply, ::program::Error> {
        Ok(match query {
            WorksQuery::Discussable { id, .. } => {
                let posting = match FINISHED.has(ctx, &id) {
                    true => Posting::Closed,
                    false => Posting::Anyone,
                };
                let access = Access {
                    posting,
                    ..Access::OPEN
                };
                WorksReply::Discussable(OWNERS.get(ctx, &id)?.map(|_| access))
            }
            WorksQuery::Hearing { id, .. } => {
                WorksReply::Hearing(OWNERS.get(ctx, &id)?.map(|owner| Hearing {
                    owner: Some(owner),
                    level: Level::All,
                }))
            }
        })
    }
}

struct Stalls {
    world: World,
    chief: u64,
}

fn seated() -> Stalls {
    let mut world = schemed();
    world.chain.seat::<Works>(WORKS);
    let chain = &world.chain;
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: WORKS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let works = Origin::Program(WORKS.into());
    let hooks = ::conversations::Op::Register {
        hooks: Hooks {
            discussable: Tags { query: 0, reply: 0 },
            may_post: None,
            told: None,
            link: None,
            hand: None,
            label: None,
        },
    };
    let hearing = ::conversations::Op::RegisterHearing {
        hearing: Tags { query: 1, reply: 1 },
    };
    for op in [hooks, hearing] {
        chain
            .submit(works.clone(), ::conversations::PROGRAM, &op)
            .unwrap();
    }
    let create = identity::Op::CreateAgent {
        name: "Chief".into(),
    };
    let chief = number(identity_op(chain, ADA, create).unwrap());
    scripted(chain, chief, CONFIG);
    Stalls { world, chief }
}

impl Stalls {
    fn chain(&self) -> &MockChain {
        &self.world.chain
    }

    fn work(&self, id: &str, owner: u64) -> Resource {
        let works = Origin::Program(WORKS.into());
        let open = WorksOp::Open {
            id: id.into(),
            owner,
        };
        self.chain().submit(works.clone(), WORKS, &open).unwrap();
        self.retell(id);
        Resource::new(WORKS, KIND, id)
    }

    fn finish(&self, id: &str) {
        let works = Origin::Program(WORKS.into());
        let finish = WorksOp::Finish { id: id.into() };
        self.chain().submit(works, WORKS, &finish).unwrap();
        self.retell(id);
    }

    fn retell(&self, id: &str) {
        let retell = ::conversations::Op::Retell {
            kind: KIND.into(),
            id: id.into(),
        };
        self.chain()
            .submit(
                Origin::Program(WORKS.into()),
                ::conversations::PROGRAM,
                &retell,
            )
            .unwrap();
    }

    fn bound(&self, resource: &Resource) -> u64 {
        let chain = self.chain();
        let open = Op::OpenThread {
            agent: self.world.agent,
            place: Place::Resource {
                resource: resource.clone(),
                root: None,
            },
        };
        let thread: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &open).unwrap()).unwrap();
        let host = chain.host(PROGRAM);
        let ctx = host.exec(chain.env(PROGRAM));
        let managed = ThreadRow {
            manager: self.chief,
            ..thread_row(chain, thread)
        };
        THREADS.put(&ctx, &thread, &managed);
        thread
    }

    fn tell(&self, resource: &Resource, id: &str, text: &str) {
        let op = ::conversations::Op::Post {
            at: ::conversations::Address::in_thread(resource.clone(), None),
            message_id: id.into(),
            blocks: ::conversations::parse_message(&format!("<@{}> {text}", self.world.agent)),
            in_timeline: false,
        };
        self.chain()
            .submit(signed(ADA), ::conversations::PROGRAM, &op)
            .unwrap();
        self.world.answered();
    }

    fn reported(&self, thread: u64) -> Option<String> {
        let chain = self.chain();
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        REPORTS.get(&ctx, &(self.chief, thread)).unwrap()
    }

    fn chief_heard(&self) -> Vec<String> {
        let asked = Query::Threads {
            agent: self.chief,
            page: PageRequest::every(),
        };
        let Reply::Threads(page) = self.chain().query(PROGRAM, &asked).unwrap() else {
            panic!("harness answers threads")
        };
        page.items
            .into_iter()
            .flat_map(|row| {
                frames(self.chain(), row.id)
                    .into_iter()
                    .chain(held(self.chain(), row.id))
            })
            .filter_map(|body| match body {
                Body::Post { text, .. } if text.starts_with("harness reports") => Some(text),
                _ => None,
            })
            .collect()
    }
}

fn ends_saying(chain: &MockChain, text: &str) {
    let words = json!([{ "type": "text", "text": text }]);
    model_says(chain, words, "end_turn");
}

#[test]
fn a_turn_ending_on_an_open_place_its_agent_owns_with_nothing_to_wake_it_is_reported_to_its_manager_once()
 {
    let stalls = seated();
    let chain = stalls.chain();
    let work = stalls.work("w1", stalls.world.agent);
    let thread = stalls.bound(&work);
    stalls.tell(&work, "m1", "build it");
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    chain.at(3, 0);
    ends_saying(chain, "Done for now.");
    let line = stalls.reported(thread).expect("its manager is told");
    assert!(line.starts_with(&format!("thread {thread} (")), "{line}");
    assert!(line.contains("nothing to wake it again"), "{line}");

    chain.at(5, 0);
    let heard = stalls.chief_heard();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(
        heard[0].contains(&format!("- thread {thread} (")),
        "{heard:?}"
    );

    chain
        .submit(signed(ADA), PROGRAM, &Op::Resume { thread })
        .unwrap();
    chain.at(7, 0);
    assert_eq!(
        stalls.reported(thread),
        None,
        "a rest with nothing new is not told again"
    );
    assert_eq!(stalls.chief_heard().len(), 1);
}

#[test]
fn a_turn_that_hands_the_turn_on_is_not_reported_and_a_later_quiet_answer_is() {
    let stalls = seated();
    let chain = stalls.chain();
    let work = stalls.work("w1", stalls.world.agent);
    let thread = stalls.bound(&work);
    stalls.tell(&work, "m1", "who decides?");
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let at = json!({ "resource": { "program": WORKS, "kind": KIND, "id": "w1" }, "anchor": [] });
    let ada = stalls.world.ada;
    let post = json!({ "at": at, "text": format!("<@{ada}> this is yours to decide") });
    turn(&stalls.world, 3, &[("p1", "post", post)]);
    chain.at(5, 0);
    assert!(
        super::wakes::wakes_of(chain, thread).is_empty(),
        "the turn ended with nothing armed"
    );
    assert_eq!(
        stalls.reported(thread),
        None,
        "a post that names someone hands the turn on"
    );

    stalls.tell(&work, "m2", "decided: go");
    chain.at(6, 0);
    ends_saying(chain, "Noted.");
    assert!(
        stalls.reported(thread).is_some(),
        "a message heard after the hand-off makes the turn the agent's again"
    );
}

#[test]
fn a_turn_that_arms_a_wait_or_ends_where_the_place_is_closed_or_someone_elses_is_not_reported() {
    let stalls = seated();
    let chain = stalls.chain();
    let waiting = stalls.work("w1", stalls.world.agent);
    let thread = stalls.bound(&waiting);
    stalls.tell(&waiting, "m1", "wait for block 50");
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let wanted = json!({ "event": { "height": 50 } });
    turn(&stalls.world, 3, &[("w1", "wait_for", wanted)]);
    answered(chain, thread, "w1");
    chain.at(5, 0);
    ends_saying(chain, "Waiting.");
    assert_eq!(stalls.reported(thread), None, "a wait will wake it");

    let elsewhere = stalls.work("w2", stalls.world.bo);
    let theirs = stalls.bound(&elsewhere);
    stalls.tell(&elsewhere, "m2", "look at this");
    chain.at(6, 0);
    ends_saying(chain, "Looked.");
    assert_eq!(
        stalls.reported(theirs),
        None,
        "the place is not the agent's"
    );

    let finishing = stalls.work("w3", stalls.world.agent);
    let finished = stalls.bound(&finishing);
    stalls.tell(&finishing, "m3", "close it");
    chain.at(7, 0);
    stalls.finish("w3");
    ends_saying(chain, "Closed.");
    assert_eq!(stalls.reported(finished), None, "the place is closed");
}
