//! Posts land despite input received after their model request, unless it buried their thread:
//! whatever arrives, one of each kind and of every kind at once, before the read or after it.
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

const SPOTS: [Spot; 3] = [Spot::Foot, Spot::Thread, Spot::Dm];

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

fn cases() -> Vec<Vec<Arrival>> {
    let every = kinds();
    let mut the_thread_is_left = every.clone();
    the_thread_is_left.retain(|arrival| !(arrival.heard && arrival.spot == Spot::Thread));
    let mut cases: Vec<Vec<Arrival>> = every.iter().map(|arrival| vec![*arrival]).collect();
    cases.extend([every, the_thread_is_left]);
    cases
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

fn posted(arrivals: &[Arrival], post: Spot) -> (Rig, (String, bool)) {
    let mut rig = Rig::open();
    let arrive = |rig: &mut Rig, phase: Phase| {
        for arrival in arrivals.iter().filter(|arrival| arrival.phase == phase) {
            rig.arrive(*arrival, post);
        }
    };
    arrive(&mut rig, Phase::Learning);
    rig.world.chain.at(2, 0);
    learn(&rig.world.chain, Some(WINDOW));
    arrive(&mut rig, Phase::Asked);
    rig.world.chain.at(3, 0);
    let first = tool_use("toolu_p", "post", rig.post(post, "first"));
    model_says(&rig.world.chain, json!([first]), "tool_use");
    arrive(&mut rig, Phase::Running);
    rig.world.chain.at(4, 0);
    let_call_run(&rig.world.chain, "toolu_p");
    let result = result_of(&rig.world.chain, rig.thread, "toolu_p");
    (rig, result)
}

fn a_post_is_refused_only_by_burying_its_thread(post: Spot) {
    let (alone, (today, failed)) = posted(&[], post);
    assert!(!failed && !alone.stale, "{today}");
    let mut buried = 0;
    for arrivals in cases() {
        let (rig, (text, failed)) = posted(&arrivals, post);
        assert_eq!(failed, rig.buried(post), "{text}: {arrivals:?}");
        let landed = rig.landed("toolu_p");
        if failed {
            assert_eq!(landed, None, "{arrivals:?}");
            buried += 1;
            continue;
        }
        let row = landed.unwrap_or_else(|| panic!("{text}: {arrivals:?}"));
        assert_eq!(row.author, Principal::Account(rig.world.agent));
        assert_eq!(crate::timelines::room(&message_of(&row)), rig.channel(post));
        assert_eq!(row.thread, root(post));
        assert_eq!(row.blocks, ::conversations::parse_message("first"));
        if !rig.stale {
            assert_eq!(text, today, "{arrivals:?}");
        }
    }
    assert_eq!(buried, usize::from(post == Spot::Thread));
}

#[test]
fn a_post_at_a_rooms_foot_lands_whatever_arrives_after_its_read() {
    a_post_is_refused_only_by_burying_its_thread(Spot::Foot);
}

#[test]
fn a_reply_lands_whatever_arrives_after_its_read_until_its_thread_is_buried() {
    a_post_is_refused_only_by_burying_its_thread(Spot::Thread);
}

#[test]
fn a_direct_message_lands_whatever_arrives_after_its_read() {
    a_post_is_refused_only_by_burying_its_thread(Spot::Dm);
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
