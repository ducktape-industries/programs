//! A conversation kept in the tables before its rows, in one row or in many, reads as its rows will,
//! moves whole at its first write or by the walk, and keeps nothing behind.
use ::program::MockHost;

use super::*;
use crate::state::{Live, THREADS};
use crate::threads::{ASKING, NOW, lasting, listen, streams as streams_of, turn as turn_of};
use crate::{Asking, Context, Usage};

const AGENT: u64 = 9;

fn row(id: u64) -> ThreadRow {
    ThreadRow {
        id,
        agent: AGENT,
        manager: 17,
        place: String::new(),
        title: format!("conversation {id}"),
        opened: 1,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: Context::Measured(0),
        compact_before: None,
        last_height: 0,
        last_time: 0,
    }
}

fn noted() -> Noted {
    abi::decode(&abi::encode(&(9u64, 4u64))).unwrap()
}

fn does() -> Does {
    Does {
        words: "builds".into(),
        kind: Some(ToolKind::Runs),
        icon: Some("hammer".into()),
    }
}

fn place() -> Place {
    Place::of_key("chat/general").unwrap()
}

fn flight(made: u64) -> Flight {
    Flight {
        made,
        moved: made,
        wait: 0,
        config: None,
        watch: None,
    }
}

fn whole(id: u64) -> Stored {
    let asking = Asking::Asked { upto: 3 };
    let thread = ThreadRow {
        asking,
        open_calls: 2,
        ..row(id)
    };
    let open = |call: &str, relays: bool, waited: bool| OpenCall {
        call: call.into(),
        relays,
        waited,
    };
    let live = |index: u64, call: &str, ended: bool| LiveCall {
        index,
        call: call.into(),
        ended,
    };
    Stored {
        thread: Some(thread),
        ask: Some(ModelAsk {
            made: 5,
            config: Some(BlobId::Sha256([7; 32])),
        }),
        calls: vec![open("a", true, false), open("b", true, true)],
        live: vec![live(0, "a", false), live(1, "b", true)],
        streams: vec![Streaming {
            watch: 40,
            call: String::new(),
            does: Some(does()),
            made: 6,
        }],
        lane: Some(Lane {
            provider: "p".into(),
            model: "m".into(),
        }),
        thinking: Some(Thinking::High),
        pick: Some(Pick {
            service: "p".into(),
            account: Some("one".into()),
            summary: None,
            label: None,
            organization: None,
        }),
        preferred: Some(("p".into(), "one".into())),
        route: Some(Route {
            service: "p".into(),
            account: None,
            summary: None,
            height: 4,
        }),
        tally: Some(Tally {
            usage: Usage::default(),
            summaries: 7,
        }),
        noted: Some(noted()),
        last_turn: Some(2),
        replies: Some(3),
        model_calls: 8,
        purpose: Some("summary".into()),
        clocks: vec![Clock {
            purpose: "summary".into(),
            execution: Some("e1".into()),
            started: Some(100),
            ended: None,
        }],
        turn: Some(Turn {
            tools: 3,
            latest: does(),
        }),
        input: Some((4, place())),
        origin: Some(place()),
    }
}

fn outcome(call: &LiveCall) -> Live {
    let result = crate::Body::Notice { text: "ran".into() };
    Live {
        call: call.call.clone(),
        outcome: call.ended.then_some(result),
    }
}

fn some<V>(map: Map<u64, V>, ctx: &ExecCtx, id: u64, value: &Option<V>)
where
    V: BorshSerialize + BorshDeserialize,
{
    if let Some(value) = value {
        map.put(ctx, &id, value);
    }
}

// as the code before the row kept it
fn keep_apart(ctx: &ExecCtx, id: u64, stored: &Stored) {
    some(THREAD, ctx, id, &stored.thread);
    if let Some(ask) = &stored.ask {
        let made = ask.made;
        let config = ask.config.expect("an ask names its configuration");
        ASKS.put(ctx, &id, &AskKept { made, config });
    }
    for call in &stored.calls {
        WITH_OPEN_CALLS.insert(ctx, &id);
        if call.waited {
            WAITED.insert(ctx, &(id, call.call.clone()));
        }
    }
    let relays = stored.calls.iter().filter(|call| call.relays);
    let relays: Vec<String> = relays.map(|call| call.call.clone()).collect();
    if !relays.is_empty() {
        RELAYING.put(ctx, &id, &relays);
    }
    for call in &stored.live {
        let key = (id, call.index);
        LIVE.outcomes().put(ctx, &key, &outcome(call)).unwrap();
    }
    for stream in &stored.streams {
        let key = (id, stream.watch);
        STREAMS.put(ctx, &key, &flight(stream.made));
        if let Some(does) = &stream.does {
            STREAMS_DO.put(ctx, &key, does);
        }
    }
    some(LANES, ctx, id, &stored.lane);
    some(THINKING, ctx, id, &stored.thinking);
    some(PICKS, ctx, id, &stored.pick);
    some(PREFERRED, ctx, id, &stored.preferred);
    some(ROUTES, ctx, id, &stored.route);
    some(TALLIES, ctx, id, &stored.tally);
    some(NOTED, ctx, id, &stored.noted);
    some(LAST_TURNS, ctx, id, &stored.last_turn);
    some(REPLIES, ctx, id, &stored.replies);
    MODEL_CALLS.put(ctx, &id, &stored.model_calls);
    some(PURPOSES, ctx, id, &stored.purpose);
    for clock in &stored.clocks {
        let key = (id, clock.purpose.clone());
        if let Some(execution) = &clock.execution {
            EXECUTIONS.put(ctx, &key, execution);
        }
        if let Some(started) = &clock.started {
            STARTS.put(ctx, &key, started);
        }
        if let Some(ended) = &clock.ended {
            ENDS.put(ctx, &key, ended);
        }
    }
    if let Some(turn) = &stored.turn {
        let words = TurnSoFar {
            tools: turn.tools,
            latest: turn.latest.words.clone(),
        };
        TURNS.put(ctx, &id, &words);
        some(KINDS, ctx, id, &turn.latest.kind);
        some(ICONS, ctx, id, &turn.latest.icon);
    }
    some(INPUTS, ctx, id, &stored.input);
    some(ORIGINS, ctx, id, &stored.origin);
}

fn keep_in_one_row(ctx: &ExecCtx, id: u64, stored: &Stored) {
    STORED.put(ctx, &id, stored);
    for call in stored.live.iter().filter(|call| call.ended) {
        let key = (id, call.index);
        LIVE.outcomes().put(ctx, &key, &outcome(call)).unwrap();
    }
}

fn rows(ctx: &ExecCtx, id: u64) -> Rows {
    Rows {
        lasting: LASTING.get(ctx, &id).unwrap(),
        now: NOW.get(ctx, &id).unwrap().expect("its row"),
        turn: crate::threads::TURNS.get(ctx, &id).unwrap(),
    }
}

fn left_apart(host: &MockHost) -> Vec<String> {
    let state = host.borrow();
    let apart = |key: &&Vec<u8>| {
        let mut prefixes = PREFIXES.iter();
        prefixes.any(|prefix| key.starts_with(prefix.as_bytes()))
    };
    let left = state.state.keys().filter(apart);
    left.map(|key| String::from_utf8_lossy(key).into_owned())
        .collect()
}

#[test]
fn a_conversation_kept_before_reads_as_its_rows_and_moves_whole_at_its_first_write() {
    for keep in [keep_apart, keep_in_one_row] {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("harness"));
        let kept = whole(1);
        let will_be = kept.clone().parted();
        keep(&ctx, 1, &kept);
        assert_eq!(gathered(&ctx, 1).unwrap(), Some(will_be.clone()));
        assert_eq!(THREADS.get(&ctx, &1).unwrap(), kept.thread);
        assert_eq!(lasting(&ctx, 1).unwrap(), will_be.lasting);
        assert_eq!(turn_of(&ctx, 1).unwrap(), kept.turn);
        assert!(!LASTING.has(&ctx, &1), "a read moves nothing");
        let heard_again = Streaming {
            made: 9,
            ..kept.streams[0].clone()
        };
        listen(&ctx, 1, heard_again.clone());
        let now = Now {
            streams: vec![heard_again],
            ..will_be.now
        };
        assert_eq!(rows(&ctx, 1), Rows { now, ..will_be });
        assert_eq!(left_apart(&host), Vec::<String>::new());
        let ended = LIVE.outcomes().get(&ctx, &(1, 1)).unwrap();
        assert!(
            ended.is_some(),
            "how a live call ended stays beside the rows"
        );
        assert!(ASKING.has(&ctx, &(AGENT, crate::state::newest_first(1))));
    }
}

#[test]
fn the_first_write_of_any_of_its_rows_brings_all_of_a_conversation() {
    let writes: [fn(&ExecCtx, &Stored); 3] = [
        |ctx, kept| THREADS.put(ctx, &1, kept.thread.as_ref().unwrap()),
        |ctx, kept| crate::threads::set_turn(ctx, 1, kept.turn.as_ref().unwrap()).unwrap(),
        |ctx, _| join(ctx, 1).unwrap(),
    ];
    for write in writes {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("harness"));
        let kept = whole(1);
        keep_in_one_row(&ctx, 1, &kept);
        write(&ctx, &kept);
        assert_eq!(rows(&ctx, 1), kept.parted());
        assert_eq!(left_apart(&host), Vec::<String>::new());
    }
}

#[test]
fn the_walk_brings_every_conversation_and_a_second_walk_changes_nothing() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let kept: Vec<(u64, Stored)> = (1..=7).map(|id| (id, whole(id))).collect();
    for (id, stored) in &kept {
        match id % 2 {
            0 => keep_in_one_row(&ctx, *id, stored),
            _ => keep_apart(&ctx, *id, stored),
        }
    }
    LANES.put(&ctx, &77, &kept[0].1.lane.clone().unwrap());
    let walk = || {
        let mut after = joined_page(&ctx, None, 2).unwrap();
        while after.is_some() {
            after = joined_page(&ctx, moves::row(after), 2).unwrap();
        }
    };
    let brought = || {
        for (id, stored) in &kept {
            assert_eq!(rows(&ctx, *id), stored.clone().parted());
        }
        assert_eq!(left_apart(&host), Vec::<String>::new());
    };
    walk();
    brought();
    walk();
    brought();
}

#[test]
fn a_walk_over_the_conversations_reads_every_kind_in_one_order() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    keep_in_one_row(&ctx, 1, &whole(1));
    for id in [3, 4] {
        keep_apart(&ctx, id, &whole(id));
    }
    for id in [2, 5] {
        THREADS.put(&ctx, &id, &row(id));
    }
    let paged = |order: Order, from: Option<u64>| -> Vec<u64> {
        let after = from.map(|id| THREADS.key(&id));
        let page = THREADS.page(&ctx, after.as_deref(), order, 3).unwrap();
        page.into_iter().map(|(id, _)| id).collect()
    };
    assert_eq!(paged(Order::Ascending, None), [1, 2, 3]);
    assert_eq!(paged(Order::Ascending, Some(3)), [4, 5]);
    assert_eq!(paged(Order::Descending, None), [5, 4, 3]);
    assert_eq!(paged(Order::Descending, Some(3)), [2, 1]);
    for before in [THREAD.key(&3_u64), STORED.key(&3_u64)] {
        let batch = THREADS.batch(&ctx, Some(&before), 3).unwrap();
        let ids: Vec<u64> = batch.rows.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, [4, 5], "a walk goes on from a key of a table before");
        assert_eq!(batch.next, None);
    }
    let at_work: BTreeSet<u64> = at_work(&ctx).unwrap().into_iter().collect();
    assert_eq!(at_work, BTreeSet::from([3, 4]));
    assert_eq!(streams_of(&ctx, 2).unwrap(), []);
}
