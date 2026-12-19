use abi::session::{Call, Event, Input, Sent};
use arena::game::{BEAT, Control, Game, HEALTH, HULL, Point, SALVOS, STEP, WIDTH};
use arena::{Arena, COURT, PROGRAM};
use program::{Env, MockHost, Principal, Program};

fn run(host: &MockHost, account: u64, tick: u64, event: Event) -> Game {
    let env = Env {
        sender: Some(Principal::Account(account)),
        ..MockHost::env(PROGRAM).root()
    };
    let ctx = host.exec(env);
    let input = Input { account, event };
    host.attempt(|| Arena::session(&ctx, Call { tick, input }))
        .unwrap();
    ctx.record(COURT).unwrap().unwrap()
}

fn sent(seq: u64, control: Control) -> Event {
    Event::Sent(Sent {
        seq,
        body: control.body(),
        scheme: abi::Scheme::Ed25519,
        key: vec![7; 32],
        proof: Vec::new(),
    })
}

fn firing() -> Control {
    Control {
        pressed: true,
        ..Control::default()
    }
}

#[test]
fn no_extra_volley_for_more_packets_and_no_slow_gun_for_fewer() {
    let host = MockHost::default();
    run(&host, 8, 0, Event::Joined);
    let moving = Control {
        horizontal: 1,
        ..firing()
    };
    let mut sparse = run(&host, 8, 1, sent(1, moving));
    let end = STEP * BEAT * 3;
    sparse.advance(end);
    let mut dense = Game::default();
    for tick in 2..=end {
        dense = run(&host, 8, tick, sent(tick, moving));
    }
    assert_eq!(sparse, dense);
    assert_eq!(dense.pilots[&8].remaining, SALVOS - 4);
    assert!(dense.shots.iter().all(|shot| shot.owner == 8));
    dense.advance(u64::MAX);
    assert_eq!(dense.pilots[&8].pos.x, WIDTH - HULL);
    assert!(!dense.moving());
}

#[test]
fn a_replayed_trigger_after_leaving_cannot_fire_in_a_new_life() {
    let host = MockHost::default();
    run(&host, 8, 0, Event::Joined);
    assert!(!run(&host, 8, 1, sent(4, firing())).shots.is_empty());
    assert!(run(&host, 8, 2, Event::Left).shots.is_empty());
    run(&host, 8, 3, Event::Joined);
    for seq in [4, 3] {
        assert!(!run(&host, 8, 4, sent(seq, firing())).moving());
    }
    let invalid = Control {
        target: Point { x: i32::MIN, y: 0 },
        ..firing()
    };
    assert!(!run(&host, 8, 5, sent(5, invalid)).moving());
    assert!(run(&host, 8, 6, sent(6, firing())).moving());
}

#[test]
fn replay_a_snapshot_through_a_lethal_burst_and_respawn_only_once() {
    let host = MockHost::default();
    run(&host, 1, 0, Event::Joined);
    let game = run(&host, 2, 1, Event::Joined);
    let aimed = Control {
        target: game.pilots[&2].pos,
        ..firing()
    };
    let burst = run(&host, 1, 2, sent(0, aimed));
    let mut replay: Game = abi::decode(&abi::encode(&burst)).unwrap();
    let end = 2_000;
    replay.advance(end);
    let live = run(&host, 1, end, sent(1, Control::default()));
    replay.steer(1, Control::default());
    assert_eq!(abi::encode(&replay), abi::encode(&live));
    assert_eq!(live.pilots[&1].score, 1);
    assert_eq!(live.pilots[&2].health, HEALTH);
    assert_ne!(live.pilots[&2].pos, aimed.target);
    assert!(live.shots.is_empty());
}
