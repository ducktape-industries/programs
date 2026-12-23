//! What a conversation's agent waits for (`wait_for`), on the strip under what its turn waits on,
//! desktop and phone, read again when a block writes its armed waits.
use super::*;

const WAITS: &str = "Waits on the pod duckpond-7";
const COMES: u64 = 12_000;

fn until() -> String {
    format!("until about {}", TIP.at(COMES))
}

fn waiting(id: u64, made: u64, event: harness::WaitFor) -> harness::WaitRow {
    harness::WaitRow {
        id,
        agent: SCOUT,
        thread: 7,
        made,
        event,
        ended: None,
    }
}

fn pod() -> harness::WaitFor {
    harness::WaitFor::Pod {
        name: "duckpond-7".into(),
    }
}

#[test]
fn a_conversation_says_what_its_agent_waits_for_and_reads_it_again_when_it_changes() {
    let net = Net {
        armed: vec![waiting(1, 9002, pod())],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(WAITS), "{:?}", cx.texts());
    let height = harness::WaitFor::Height { height: COMES };
    shared.borrow_mut().armed.push(waiting(2, 9003, height));
    let changes = cx.host().stand::<harness::Harness>();
    changes.moved();
    cx.run_until_parked();
    let both = format!("{WAITS} · {}", until());
    assert!(cx.has_text(&both), "{:?}", cx.texts());
    shared.borrow_mut().armed.clear();
    changes.moved();
    cx.run_until_parked();
    assert!(cx.find("thread-armed").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_says_what_its_agent_waits_for() {
    let net = Net {
        armed: vec![waiting(1, 9002, pod())],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    for key in [
        "agent-12",
        "agent-tab-conversations",
        "thread-7",
        "thread-details",
    ] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    assert!(cx.has_text(WAITS), "{:?}", cx.texts());
    assert!(cx.find("thread-armed").is_some());
}

#[test]
fn an_agents_row_says_what_it_waits_for_and_follows_a_new_wait() {
    let net = Net {
        armed: vec![waiting(1, 9002, pod())],
        ..Net::default()
    };
    let (mut cx, shared) = seated(net, EDDY);
    let working = format!("in #general · waiting for the model {}", since());
    let row = format!("{working} · waits on the pod duckpond-7");
    assert!(cx.has_text(&row), "{row}: {:?}", cx.texts());
    let height = harness::WaitFor::Height { height: COMES };
    shared.borrow_mut().armed.push(waiting(2, 9003, height));
    let changes = cx.host().stand::<harness::Harness>();
    changes.moved();
    cx.run_until_parked();
    let both = format!("{working} · waits {} · 1 more wait", until());
    assert!(cx.has_text(&both), "{both}: {:?}", cx.texts());
}

#[test]
fn an_agents_row_counts_only_the_waits_not_over() {
    let mut over = waiting(1, 9001, harness::WaitFor::Height { height: 9_005 });
    over.ended = Some(harness::Ended {
        height: 9_005,
        text: "block 9005 has come".into(),
    });
    let net = Net {
        armed: vec![over, waiting(2, 9002, pod())],
        ..Net::default()
    };
    let (cx, _) = seated(net, EDDY);
    let working = format!("in #general · waiting for the model {}", since());
    let row = format!("{working} · waits on the pod duckpond-7");
    assert!(cx.has_text(&row), "{row}: {:?}", cx.texts());
}

#[test]
fn a_wait_for_a_persons_answer_names_them_and_the_room() {
    let answer = harness::WaitFor::Message {
        channel: "general".into(),
        from: Some(ADA),
        mentions_me: false,
    };
    let net = Net {
        armed: vec![waiting(1, 9002, answer)],
        ..Net::default()
    };
    let (mut cx, _) = seated(net, EDDY);
    let working = format!("in #general · waiting for the model {}", since());
    let row = format!("{working} · waits on Ada’s answer in #general");
    assert!(cx.has_text(&row), "{row}: {:?}", cx.texts());
    for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
    let strip = "Waits on Ada’s answer in #general";
    assert!(cx.has_text(strip), "{:?}", cx.texts());
}

#[test]
fn a_wait_for_a_message_names_its_place_as_a_person_knows_it() {
    const ROOM: &str = "channel-18df5a416a71b5fa-1792250406982472";
    for (channel, called) in [
        (ROOM, "#payments"),
        ("dm-7-12", "DM · Eddy"),
        ("/ducktape-industries/task task 1952", "task 1952"),
    ] {
        let message = harness::WaitFor::Message {
            channel: channel.into(),
            from: None,
            mentions_me: true,
        };
        let mut net = Net {
            armed: vec![waiting(1, 9002, message)],
            ..Net::default()
        };
        net.rooms.push((ROOM.to_owned(), "payments".to_owned()));
        let (mut cx, _) = seated(net, EDDY);
        let working = format!("in #general · waiting for the model {}", since());
        let row = format!("{working} · waits on a message in {called}");
        assert!(cx.has_text(&row), "{row}: {:?}", cx.texts());
        for key in ["agent-12", "agent-tab-conversations", "thread-7"] {
            cx.simulate_click(key);
            cx.run_until_parked();
        }
        let strip = format!("Waits on a message in {called}");
        assert!(cx.has_text(&strip), "{strip}: {:?}", cx.texts());
    }
}
