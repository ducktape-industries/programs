//! Posts land despite input received after their model request, unless it buried their thread.
use proptest::prelude::*;
use proptest::sample::subsequence;
use proptest::test_runner::{Config, TestRng, TestRunner};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Foot,
    Thread,
    Dm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Learning,
    Asked,
    Running,
}

#[derive(Clone, Copy, Debug)]
struct Arrival {
    spot: Spot,
    phase: Phase,
    heard: bool,
}

#[derive(Clone, Debug)]
struct Case {
    arrivals: Vec<Arrival>,
    post: Spot,
}

const SPOTS: [Spot; 3] = [Spot::Foot, Spot::Thread, Spot::Dm];

fn spot() -> impl Strategy<Value = Spot> {
    prop_oneof![Just(Spot::Foot), Just(Spot::Thread), Just(Spot::Dm)]
}

const PHASES: [Phase; 3] = [Phase::Learning, Phase::Asked, Phase::Running];

fn kinds() -> Vec<Arrival> {
    let mut kinds = Vec::new();
    for spot in SPOTS {
        for phase in PHASES {
            for heard in [false, true] {
                kinds.push(Arrival { spot, phase, heard });
            }
        }
    }
    kinds
}

fn cases() -> impl Strategy<Value = Case> {
    let kinds = kinds();
    let every = kinds.len();
    (subsequence(kinds, 0..=every), spot()).prop_map(|(arrivals, post)| Case { arrivals, post })
}

fn runner() -> TestRunner {
    let config = Config {
        failure_persistence: None,
        ..Config::default()
    };
    let rng = TestRng::deterministic_rng(config.rng_algorithm);
    TestRunner::new_with_rng(config, rng)
}

fn root(spot: Spot) -> Option<u64> {
    match spot {
        Spot::Thread => Some(1),
        Spot::Foot | Spot::Dm => None,
    }
}

struct Rig {
    world: World,
    thread: u64,
    dm: String,
    sent: u64,
    newer: u64,
    stale: bool,
}

impl Rig {
    fn open() -> Rig {
        let world = world();
        let dm = chat::Op::CreateDmChannel {
            counterpart: world.agent,
            name: "scout".into(),
        };
        world.chain.submit(signed(ADA), chat::PROGRAM, &dm).unwrap();
        let dm = chat::dm_channel_id(world.ada, world.agent);
        let thread = world.mention("m0", "start a thread");
        Rig {
            world,
            thread,
            dm,
            sent: 0,
            newer: 0,
            stale: false,
        }
    }

    fn channel(&self, spot: Spot) -> String {
        match spot {
            Spot::Foot | Spot::Thread => "general".into(),
            Spot::Dm => self.dm.clone(),
        }
    }

    fn arrive(&mut self, arrival: Arrival, post: Spot) {
        self.sent += 1;
        let agent = self.world.agent;
        let (key, spot, text) = match (arrival.heard, arrival.spot) {
            (true, spot) => (ADA, spot, format!("<@{agent}> note {}", self.sent)),
            (false, Spot::Dm | Spot::Thread) => (BO, Spot::Foot, format!("chatter {}", self.sent)),
            (false, spot) => (BO, spot, format!("chatter {}", self.sent)),
        };
        let before = held(&self.world.chain, self.thread).len();
        let op = ::conversations::Op::Post {
            at: ::conversations::Address::in_thread(chat::room(&self.channel(spot)), root(spot)),
            message_id: format!("a{}", self.sent),
            blocks: ::conversations::parse_message(&text),
            in_timeline: false,
        };
        self.world
            .chain
            .submit(signed(key), ::conversations::PROGRAM, &op)
            .unwrap();
        match spot {
            Spot::Foot => self.newer += 1,
            Spot::Thread => self.newer = 0,
            Spot::Dm => {}
        }
        let held_now = held(&self.world.chain, self.thread).len() > before;
        let after_read = arrival.phase != Phase::Learning;
        self.stale |= held_now && after_read && spot == post;
    }

    fn buried(&self, post: Spot) -> bool {
        post == Spot::Thread && self.newer >= crate::buried::NEWER_POSTS
    }

    fn post(&self, spot: Spot, text: &str) -> Value {
        match root(spot) {
            Some(root) => {
                json!({ "at": room_at(&self.channel(spot)), "text": text, "reply_to": root })
            }
            None => json!({ "at": room_at(&self.channel(spot)), "text": text }),
        }
    }

    fn landed(&self, call: &str) -> Option<::conversations::MsgRow> {
        let asked = ::conversations::Query::MessageById {
            message_id: format!("harness-{}-{call}", self.thread),
        };
        match self
            .world
            .chain
            .query(::conversations::PROGRAM, &asked)
            .unwrap()
        {
            ::conversations::Reply::Message(row) => row,
            other => panic!("{other:?}"),
        }
    }
}

fn posted(case: &Case) -> (Rig, (String, bool)) {
    let mut rig = Rig::open();
    let arrive = |rig: &mut Rig, phase: Phase| {
        let now = case
            .arrivals
            .iter()
            .filter(|arrival| arrival.phase == phase);
        for arrival in now {
            rig.arrive(*arrival, case.post);
        }
    };
    arrive(&mut rig, Phase::Learning);
    rig.world.chain.at(2, 0);
    learn(&rig.world.chain, Some(WINDOW));
    arrive(&mut rig, Phase::Asked);
    rig.world.chain.at(3, 0);
    let first = tool_use("toolu_p", "post", rig.post(case.post, "first"));
    model_says(&rig.world.chain, json!([first]), "tool_use");
    arrive(&mut rig, Phase::Running);
    rig.world.chain.at(4, 0);
    let_call_run(&rig.world.chain, "toolu_p");
    let result = result_of(&rig.world.chain, rig.thread, "toolu_p");
    (rig, result)
}

#[test]
fn a_post_with_nothing_heard_from_its_place_after_its_read_lands_as_it_does_today() {
    let today: Vec<(Spot, String)> = SPOTS
        .into_iter()
        .map(|spot| {
            let alone = Case {
                arrivals: Vec::new(),
                post: spot,
            };
            let (rig, (text, failed)) = posted(&alone);
            assert!(!failed && !rig.stale, "{text}");
            (spot, text)
        })
        .collect();
    let quiet = cases().prop_map(|mut case| {
        let post = case.post;
        for arrival in &mut case.arrivals {
            if arrival.heard && arrival.spot == post {
                arrival.phase = Phase::Learning;
            }
        }
        case
    });
    let checked = runner().run(&quiet, |case| {
        let (rig, (text, failed)) = posted(&case);
        prop_assert!(
            !rig.stale,
            "nothing heard from the post's place came after its read"
        );
        prop_assume!(!rig.buried(case.post));
        let expected = today
            .iter()
            .find(|(spot, _)| *spot == case.post)
            .map(|(_, text)| text);
        prop_assert_eq!(Some(&text), expected);
        prop_assert!(!failed);
        let landed = rig.landed("toolu_p").map(|row| {
            let room = crate::rooms::room(&row);
            (row.author, room, row.thread, row.blocks)
        });
        let wanted = (
            Principal::Account(rig.world.agent),
            rig.channel(case.post),
            root(case.post),
            ::conversations::parse_message("first"),
        );
        prop_assert_eq!(landed, Some(wanted));
        Ok(())
    });
    if let Err(error) = checked {
        panic!("{error}");
    }
}

#[test]
fn heard_messages_refuse_a_post_only_by_burying_its_thread() {
    let checked = runner().run(&cases(), |case| {
        let (rig, (text, failed)) = posted(&case);
        prop_assert_eq!(failed, rig.buried(case.post), "{}", text);
        prop_assert_eq!(rig.landed("toolu_p").is_some(), !failed);
        Ok(())
    });
    if let Err(error) = checked {
        panic!("{error}");
    }
}

#[test]
fn a_message_a_wait_heard_after_the_read_does_not_refuse_a_post() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me when Bo writes here", Some(WINDOW));
    let wanted = json!({ "event": { "message": { "channel": "general", "from": world.bo } } });
    super::schedule::turn(&world, 3, &[("w1", "wait_for", wanted)]);
    chain.at(6, 0);
    world.mention("m2", "and one more thing");
    world.post(BO, "general", "b1", "Bo is here");
    let woke = held(chain, thread)
        .into_iter()
        .any(|body| body.heard_input() && body.text().ends_with("Bo is here"));
    assert!(woke, "the wake reached the conversation after its read");
    chain.at(7, 0);
    let first = json!({ "at": room_at("general"), "text": "first" });
    model_says(
        chain,
        json!([tool_use("toolu_p", "post", first)]),
        "tool_use",
    );
    chain.at(8, 0);
    let_call_run(chain, "toolu_p");
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(!failed, "{text}");
}

fn notified(world: &World, id: &str) {
    let op = ::conversations::Op::Notify {
        at: ::conversations::Address::in_thread(chat::room("general"), None),
        message_id: id.into(),
        notice: ::conversations::Notice {
            kind: "pod".into(),
            group: id.into(),
            subject: format!("pod {id}"),
            link: None,
            status: ::conversations::message::Status::Failed,
            detail: "exit code 1".into(),
            concerns: vec![world.agent],
        },
        by: None,
        text: Some(format!("<@{}>", world.agent)),
    };
    world
        .chain
        .submit(signed(BO), ::conversations::PROGRAM, &op)
        .unwrap();
}

fn lands(world: &World, thread: u64, at: u64) {
    let chain = &world.chain;
    chain.at(at + 1, 0);
    let_call_run(chain, "toolu_p");
    let (text, failed) = result_of(chain, thread, "toolu_p");
    assert!(!failed, "{text}");
    let asked = ::conversations::Query::MessageById {
        message_id: format!("harness-{thread}-toolu_p"),
    };
    let ::conversations::Reply::Message(Some(row)) =
        chain.query(::conversations::PROGRAM, &asked).unwrap()
    else {
        panic!("the post landed")
    };
    assert_eq!(row.blocks, ::conversations::parse_message("first"));
}

#[test]
fn a_notice_heard_from_its_place_after_the_read_leaves_a_post_to_land() {
    let world = world();
    let chain = &world.chain;
    let thread = world.opened("m1", "post when you can", Some(WINDOW));
    chain.at(3, 0);
    let first = json!({ "at": room_at("general"), "text": "first" });
    model_says(
        chain,
        json!([tool_use("toolu_p", "post", first)]),
        "tool_use",
    );
    notified(&world, "n1");
    let heard = frames(chain, thread)
        .into_iter()
        .chain(held(chain, thread))
        .any(|body| body.text().contains("pod n1 failed — exit code 1"));
    assert!(heard, "the notice reached the conversation after its read");
    lands(&world, thread, 3);
}

#[test]
fn a_notice_a_wait_heard_after_the_read_leaves_a_post_into_its_place_to_land() {
    let world = super::schedule::schemed();
    let chain = &world.chain;
    let thread = world.opened("m1", "wake me when Bo's pod ends", Some(WINDOW));
    let wanted = json!({ "event": { "message": { "channel": "general", "from": world.bo } } });
    super::schedule::turn(&world, 3, &[("w1", "wait_for", wanted)]);
    chain.at(6, 0);
    world.mention("m2", "and one more thing");
    notified(&world, "n1");
    let woke = held(chain, thread)
        .into_iter()
        .any(|body| body.heard_input() && body.text().contains("pod n1 failed"));
    assert!(woke, "the notice ended the wait after the read");
    chain.at(7, 0);
    let first = json!({ "at": room_at("general"), "text": "first" });
    model_says(
        chain,
        json!([tool_use("toolu_p", "post", first)]),
        "tool_use",
    );
    lands(&world, thread, 7);
}
