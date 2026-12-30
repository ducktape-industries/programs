//! One delivered frame keeps a live draft before stream completion and dispatches
//! the completed post without event-level callback and storage amplification.
use super::*;

#[test]
fn a_delivered_frame_updates_the_live_post_once_and_keeps_completed_dispatch() {
    let world = world();
    super::super::super::public_activity::bind(&world);
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let pieces = std::iter::once(
        r#"{"at":{"resource":{"program":"ducktape-industries/chat","kind":"room","id":"general"}},"text":""#,
    )
    .chain(std::iter::repeat_n("body ", 32))
    .chain([r#"done","ends_turn":true}"#])
    .collect::<Vec<_>>();
    let events = post_events("toolu_frame", &pieces);
    through(chain, &request, &events, 5);
    let adapted = adapted::adapted(&events);
    let frame = (5..events.len() - 3)
        .map(|seq| model::Event {
            id: request.id,
            seq: seq as u64,
            data: adapted[seq].clone(),
        })
        .collect::<Vec<_>>();
    let host = chain.host(PROGRAM);
    let before_pieces = super::super::kept_rows(chain, thread).1.len();
    let before = host.borrow().work;
    let stored = host.borrow().state.clone();
    let emitted = chain.host(model::PROGRAM).borrow().work.emissions;
    let started = std::time::Instant::now();
    node(chain, NodeSaid::Events(frame.clone())).unwrap();
    let elapsed = started.elapsed();
    let after = host.borrow().work;
    let callbacks = chain.host(model::PROGRAM).borrow().work.emissions - emitted;
    let changed = host
        .borrow()
        .state
        .iter()
        .filter(|(key, value)| stored.get(*key) != Some(*value))
        .count();
    println!(
        "frame_cost events={} callbacks={} sets={} deletes={} gets={} scanned={} distinct_final_changes={} native_ns={}",
        frame.len(),
        callbacks,
        after.sets - before.sets,
        after.deletes - before.deletes,
        after.gets - before.gets,
        after.scanned - before.scanned,
        changed,
        elapsed.as_nanos()
    );
    let text = format!("{}done", "body ".repeat(32));
    assert_eq!(drafts(chain), [writing(&text)]);
    let id = format!("harness-{thread}-toolu_frame");
    assert!(message(chain, &id).is_none());
    assert_eq!(callbacks, 1, "one callback for the delivered frame");
    let (_, kept) = super::super::kept_rows(chain, thread);
    assert_eq!(
        kept.len(),
        before_pieces + 1,
        "one piece for this frame of post input"
    );
    from(chain, &request, &events, events.len() - 3);
    end(chain, &request, events.len() as u64);
    ran(chain, "toolu_frame");
    let posted = message(chain, &id).unwrap();
    assert_eq!(posted.text, text);
    assert_eq!((posted.rev, posted.edited), (0, false));
    assert!(drafts(chain).is_empty());
}

#[test]
fn one_frame_dispatches_each_completed_tool_before_the_reply_ends() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let events = vec![
        began(),
        calls(0, "toolu_first", "network_accounts"),
        input(0, "{}"),
        stops(0),
        calls(1, "toolu_second", "network_accounts"),
        input(1, "{}"),
        stops(1),
        writes(2, "Still streaming."),
    ];
    let adapted = adapted::adapted(&events);
    let frame = adapted
        .into_iter()
        .enumerate()
        .map(|(seq, data)| model::Event {
            id: request.id,
            seq: seq as u64,
            data,
        })
        .collect();
    node(chain, NodeSaid::Events(frame)).unwrap();
    for call in ["toolu_first", "toolu_second"] {
        assert_eq!(call_state(chain, thread, call), Some(CallState::Relaying));
    }
    assert_eq!(
        partial(chain, thread).unwrap().said.last(),
        Some(&Said::Text("Still streaming.".into()))
    );
    for (height, call) in [(4, "toolu_first"), (5, "toolu_second")] {
        chain.at(height, 0);
        let_call_run(chain, call);
        assert!(matches!(
            call_state(chain, thread, call),
            Some(CallState::Done { failed: false, .. })
        ));
    }
    assert!(turns(chain, thread).is_empty());
    assert!(matches!(
        thread_row(chain, thread).asking,
        Asking::Asked { .. }
    ));
    let mut complete = events;
    complete.push(stops(2));
    complete.extend(ended("tool_use"));
    from(chain, &request, &complete, 8);
    end(chain, &request, complete.len() as u64);
    assert_eq!(turns(chain, thread).len(), 1);
}

#[test]
fn a_restart_inside_one_frame_voids_the_pending_old_tool_and_starts_the_new_one() {
    let world = world();
    let chain = &world.chain;
    let (thread, request) = asked(&world);
    let old = vec![
        began(),
        calls(0, "toolu_old", "network_accounts"),
        input(0, "{}"),
        stops(0),
    ];
    let new = vec![
        began(),
        calls(0, "toolu_new", "network_accounts"),
        input(0, "{}"),
        stops(0),
        writes(1, "New reply."),
    ];
    let frame = [&old, &new]
        .into_iter()
        .flat_map(|events| {
            adapted::adapted(events)
                .into_iter()
                .enumerate()
                .map(|(seq, data)| model::Event {
                    id: request.id,
                    seq: seq as u64,
                    data,
                })
        })
        .collect();
    node(chain, NodeSaid::Events(frame)).unwrap();
    assert!(matches!(
        call_state(chain, thread, "toolu_old"),
        Some(CallState::Voided { .. })
    ));
    assert_eq!(
        call_state(chain, thread, "toolu_new"),
        Some(CallState::Relaying)
    );
    assert_eq!(
        partial(chain, thread).unwrap().said.last(),
        Some(&Said::Text("New reply.".into()))
    );
    for (height, call) in [(4, "toolu_old"), (5, "toolu_new")] {
        chain.at(height, 0);
        let_call_run(chain, call);
    }
    assert!(matches!(
        call_state(chain, thread, "toolu_old"),
        Some(CallState::Voided { .. })
    ));
    assert!(matches!(
        call_state(chain, thread, "toolu_new"),
        Some(CallState::Done { failed: false, .. })
    ));
}
