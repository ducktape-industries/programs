//! `Hand`: an agent's open conversation hands text to another of its own, which hears it as a
//! harness notice naming the sender and wakes with it; a closed one's heir takes it, and the
//! answers the call names in owed move with it.
use super::places::{channel, opened_at};
use super::schedule::{refused, schemed, succeeded};
use super::*;

fn hand(from: u64, to: u64, text: &str) -> Value {
    let op = json!({ "hand": { "from": from, "to": to, "text": text } });
    json!({ "program": PROGRAM, "op": op })
}

fn told(chain: &MockChain, thread: u64) -> Vec<String> {
    (frames(chain, thread).into_iter())
        .chain(held(chain, thread))
        .filter(|body| body.heard_input())
        .map(|body| body.text())
        .collect()
}

#[test]
fn a_conversation_hands_text_to_another_of_its_agent_which_hears_who_handed_it_and_wakes() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened("m1", "steer the builders", Some(WINDOW));
    for room in ["task", "ops", "done"] {
        channel(&world, room);
    }
    let work = opened_at(&world, "task");
    let ops = opened_at(&world, "ops");
    let done = opened_at(&world, "done");
    let close = Op::Close { thread: done };
    chain.submit(signed(ADA), PROGRAM, &close).unwrap();
    assert!(thread_row(chain, work).asking == crate::Asking::Idle);
    chain.at(3, 0);
    let steer = "STEER: rebase on main first.";
    let uses = [
        ("h1", hand(canonical, work, steer)),
        ("h2", hand(canonical, ops, "The heir takes this.")),
        ("h3", hand(canonical, canonical, "to myself")),
        ("h4", hand(canonical, work, "  ")),
        ("h5", hand(canonical, done, "too late")),
    ];
    let said: Vec<Value> = uses
        .iter()
        .map(|(id, input)| tool_use(id, "network_call", input.clone()))
        .collect();
    model_says(chain, Value::Array(said), "tool_use");
    let renew = Op::Renew { thread: ops };
    let heir: u64 = abi::decode(&chain.submit(signed(ADA), PROGRAM, &renew).unwrap()).unwrap();
    chain.at(4, 0);
    for (id, _) in &uses {
        let_call_run(chain, id);
    }

    succeeded(chain, canonical, "h1");
    let head = format!("harness handed from={canonical} block=");
    let handed = |thread: u64, text: &str| {
        let tail = format!("\n{text}");
        told(chain, thread)
            .iter()
            .any(|said| said.starts_with(&head) && said.ends_with(&tail))
    };
    assert!(handed(work, steer), "{:?}", told(chain, work));
    assert!(
        thread_row(chain, work).asking != crate::Asking::Idle,
        "the handed text wakes the conversation it reaches"
    );
    succeeded(chain, canonical, "h2");
    assert!(
        handed(heir, "The heir takes this."),
        "{:?}",
        told(chain, heir)
    );
    let itself = refused(chain, canonical, "h3");
    assert!(itself.contains("not to itself"), "{itself}");
    let blank = refused(chain, canonical, "h4");
    assert!(blank.contains("carries text"), "{blank}");
    let closed = refused(chain, canonical, "h5");
    assert!(
        closed.contains("no conversation took its place"),
        "{closed}"
    );

    let op = Op::Hand {
        from: canonical,
        to: work,
        text: steer.into(),
    };
    let refusal = chain.submit(signed(ADA), PROGRAM, &op).unwrap_err();
    assert_eq!(refusal.code, code::UNAUTHORIZED, "{}", refusal.message);
}

#[test]
fn a_hand_naming_what_it_owes_moves_it_to_the_conversation_it_hands_to() {
    let world = schemed();
    let chain = &world.chain;
    let canonical = world.opened_owing("m1", "steer the builders", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    channel(&world, "task");
    let work = opened_at(&world, "task");
    chain.at(3, 0);
    let mut input = hand(canonical, work, "Yours now.");
    input["owed"] = json!(lines);
    model_says(
        chain,
        json!([tool_use("h1", "network_call", input)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "h1");
    succeeded(chain, canonical, "h1");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for line in &lines {
        let record = crate::owed::RECORDS.get(&ctx, line).unwrap();
        assert_eq!(record.and_then(|record| record.held_by), Some(work));
    }
}

#[test]
fn an_op_that_posts_nothing_leaves_the_answer_it_names_owed_and_says_so() {
    let world = schemed();
    let chain = &world.chain;
    let thread = world.opened_owing("m1", "note it for later", Some(WINDOW));
    let lines = owed_lines(chain, world.agent);
    chain.at(3, 0);
    let op = json!({ "note_to_self": { "text": "Look again." } });
    let input = json!({ "program": PROGRAM, "op": op, "owed": lines });
    model_says(
        chain,
        json!([tool_use("n1", "network_call", input)]),
        "tool_use",
    );
    chain.at(4, 0);
    let_call_run(chain, "n1");
    let (said, failed) = result_of(chain, thread, "n1");
    assert!(!failed, "{said}");
    let answer: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(answer["ok"], true, "{said}");
    let still = answer["still_owed"].as_str().unwrap_or_default();
    assert!(still.contains(&format!("owed {lines:?} stands")), "{said}");
    let sent_by = answer["sent_by"].as_str().unwrap_or_default();
    let itself = format!(
        "you, account {}, not Ada (account {})",
        world.agent, world.ada
    );
    assert!(sent_by.starts_with(&itself), "{said}");
    assert_eq!(owed_lines(chain, world.agent), lines);
}
