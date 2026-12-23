use abi::session::{Call, Event, Input, Sent};
use arena::game::{
    BEAT, Bolt, Control, DASH, GOAL, HEALTH, HULL, Point, Round, SALVOS, SHIELD, STEP, TILE, UNIT,
    VALUE, Victory, WIDTH,
};
use arena::relays::{Power, WALLS};
use arena::{Arena, COURT, PROGRAM, RELAYS, RETIRED_NUMBERS, RUSH};
use program::{Env, MockHost, Principal, Program, Range};

fn run(host: &MockHost, account: u64, tick: u64, event: Event) -> Round {
    let env = Env {
        sender: Some(Principal::Account(account)),
        ..MockHost::env(PROGRAM).root()
    };
    let ctx = host.exec(env);
    let input = Input { account, event };
    host.attempt(|| Arena::session(&ctx, Call { tick, input }))
        .unwrap();
    Round {
        game: ctx.record(COURT).unwrap().unwrap(),
        rush: ctx.record(RUSH).unwrap().unwrap(),
        relays: ctx.record(RELAYS).unwrap().unwrap(),
    }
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
    let mut dense = Round::default();
    for tick in 2..=end {
        dense = run(&host, 8, tick, sent(tick, moving));
    }
    assert_eq!(sparse, dense);
    assert_eq!(dense.game.pilots[&8].remaining, SALVOS - 4);
    assert!(dense.game.shots.iter().all(|shot| shot.owner == 8));
    dense.advance(u64::MAX);
    assert_eq!(dense.game.pilots[&8].pos.x, WIDTH - HULL);
    assert!(!dense.game.moving());
}

#[test]
fn a_visitor_leaves_nothing_behind_and_starts_a_new_life() {
    let host = MockHost::default();
    host.exec(MockHost::env(PROGRAM).root())
        .put([RETIRED_NUMBERS, b"8"].concat(), &4_u64);
    run(&host, 8, 0, Event::Joined);
    assert!(!run(&host, 8, 1, sent(1, firing())).game.shots.is_empty());
    assert!(run(&host, 8, 2, Event::Left).game.shots.is_empty());
    let ctx = host.exec(MockHost::env(PROGRAM).root());
    let kept = ctx
        .scan(Range::prefix(b""))
        .into_iter()
        .map(|entry| entry.key);
    assert_eq!(kept.collect::<Vec<_>>(), [COURT, RELAYS, RUSH]);
    assert!(!run(&host, 8, 3, Event::Joined).game.moving());
    let invalid = Control {
        target: Point { x: i32::MIN, y: 0 },
        ..firing()
    };
    assert!(!run(&host, 8, 5, sent(5, invalid)).game.moving());
    let of_the_stay_before = run(&host, 8, 6, sent(2, firing()));
    assert!(!of_the_stay_before.game.moving());
    assert!(run(&host, 8, 6, sent(6, firing())).game.moving());
}

#[test]
fn replay_a_snapshot_through_a_lethal_burst_and_respawn_only_once() {
    let host = MockHost::default();
    run(&host, 1, 0, Event::Joined);
    let game = run(&host, 2, 1, Event::Joined);
    let aimed = Control {
        target: game.game.pilots[&2].pos,
        ..firing()
    };
    let burst = run(&host, 1, 2, sent(0, aimed));
    let mut replay = Round {
        game: abi::decode(&abi::encode(&burst.game)).unwrap(),
        rush: abi::decode(&abi::encode(&burst.rush)).unwrap(),
        relays: abi::decode(&abi::encode(&burst.relays)).unwrap(),
    };
    let end = 2_000;
    replay.advance(end);
    let live = run(&host, 1, end, sent(1, Control::default()));
    replay.steer(1, Control::default());
    assert_eq!(replay, live);
    assert_eq!(live.game.pilots[&1].score, 1);
    assert_eq!(live.game.pilots[&2].health, HEALTH);
    assert_ne!(live.game.pilots[&2].pos, aimed.target);
    assert!(live.game.shots.is_empty());
}

#[test]
fn final_salvo_charges_a_dash_and_the_release_itself_banks_the_core() {
    let host = MockHost::default();
    let start = run(&host, 7, 0, Event::Joined);
    let target = start.rush.core;
    let aim = Control { target, ..firing() };
    let mut prospect = run(&host, 7, 0, sent(0, aim));
    let charged = STEP * BEAT * u64::from(SALVOS - 1);
    prospect.project(charged);
    assert_eq!(prospect.landing(7), Some(target));
    prospect.predict(7, Control::default());
    assert_eq!(prospect.game.pilots[&7].pos, target);
    assert_eq!(prospect.rush.armor, SHIELD);
    assert!(prospect.rush.captures.is_empty());
    let taken = run(&host, 7, charged, sent(2, Control::default()));
    assert_eq!(taken.game.pilots[&7].pos, target);
    assert_eq!(taken.rush.captures[&7], 1);
    assert_ne!(taken.rush.core, target);
    assert_eq!(taken.rush.points(7, &taken.game.pilots[&7]), VALUE);
    assert_eq!(taken.rush.prize, Some((charged / STEP, target, 7)));
    let repeated = run(&host, 7, charged, sent(3, Control::default()));
    assert_eq!(repeated, taken);
    let empty = run(&host, 7, charged, Event::Left);
    assert_eq!(empty.rush, Round::default().rush);
}

#[test]
fn letting_go_early_only_rearms_even_if_the_core_is_open() {
    let host = MockHost::default();
    let start = run(&host, 7, 0, Event::Joined);
    let aim = Control {
        target: start.rush.core,
        ..firing()
    };
    run(&host, 7, 0, sent(0, aim));
    let released = run(&host, 7, STEP * BEAT * 3, sent(2, Control::default()));
    assert_eq!(released.rush.armor, 0);
    assert!(released.rush.trail.is_none());
    assert_eq!(released.game.pilots[&7].pos, Point::CENTER);
    let walk = Control {
        vertical: -1,
        ..Control::default()
    };
    let mut whole = run(&host, 7, STEP * BEAT * 3, sent(3, walk));
    let mut split = whole.clone();
    whole.advance(u64::MAX);
    split.advance(900);
    split.advance(u64::MAX);
    assert_eq!(whole, split);
    assert_eq!(whole.rush.captures[&7], 1);
}

#[test]
fn a_steal_at_eight_beats_nine_and_the_next_public_race_starts_clean() {
    let mut race = Round::default();
    race.game.join(11);
    race.game.join(12);
    race.game.pilots.get_mut(&11).unwrap().score = GOAL - 1;
    let thief = race.game.pilots.get_mut(&12).unwrap();
    thief.score = GOAL - VALUE;
    thief.pos = race.rush.core;
    race.rush.armor = 0;
    race.advance(STEP);
    assert_eq!(race.rush.champion, Some(Victory::Core(12)));
    assert_eq!(race.game.pilots.len(), 2);
    assert!(race.game.pilots.values().all(|ship| ship.score == 0));
    assert!(race.rush.captures.is_empty());
    assert_eq!(race.rush.armor, SHIELD);
    assert!(race.game.shots.is_empty());
}

#[test]
fn knockout_at_match_point_ends_the_race_even_without_a_core() {
    let mut race = Round::default();
    race.game.join(1);
    race.game.join(2);
    race.game.pilots.get_mut(&1).unwrap().score = GOAL - 1;
    let aim = Control {
        target: race.game.pilots[&2].pos,
        ..firing()
    };
    race.steer(1, aim);
    race.advance(2_000);
    assert_eq!(race.rush.champion, Some(Victory::Knockout(1)));
    assert_eq!(race.game.pilots[&1].score, 0);
    assert_eq!(race.game.pilots[&2].health, HEALTH);
}

#[test]
fn passing_stations_without_firing_builds_the_same_loadout_across_input_gaps() {
    let host = MockHost::default();
    run(&host, 8, 0, Event::Joined);
    let fly = |horizontal| Control {
        horizontal,
        ..Control::default()
    };
    let mut split = run(&host, 8, 0, sent(0, fly(-1)));
    let left = 240 * STEP;
    let right = left + 480 * STEP;
    for tick in (STEP..=right).step_by(STEP as usize) {
        split.advance(tick);
        if tick == left {
            split.steer(8, fly(1));
        }
    }
    let first = run(&host, 8, left, sent(2, fly(1)));
    assert_eq!(first.relays.rail, Some(8));
    let armed = run(&host, 8, right, sent(3, fly(1)));
    assert_eq!(armed, split);
    assert_eq!(armed.relays.twin, Some(8));
    let volley = run(&host, 8, right, sent(4, firing()));
    let [a, b] = volley.game.shots.as_slice() else {
        panic!("expected paired shots")
    };
    assert_ne!(a.pos.y, b.pos.y);
    assert_eq!(a.velocity, b.velocity);
    assert_eq!(a.velocity.x, -9 * UNIT);
    assert_eq!(run(&host, 8, right, Event::Left).relays, Default::default());
}

#[test]
fn a_defended_socket_changes_hands_only_after_its_owner_moves_off() {
    let mut race = Round::default();
    race.game.join(1);
    race.game.join(2);
    let (site, power, _) = race.relays.stations().next().unwrap();
    assert_eq!(power, Power::Rail);
    race.game.pilots.get_mut(&2).unwrap().pos = site;
    race.advance(STEP);
    race.game.pilots.get_mut(&1).unwrap().pos = site;
    race.advance(STEP * 2);
    assert_eq!(race.relays.rail, Some(2));
    race.leave(2);
    assert_eq!(race.relays.rail, Some(1));
    let mut thief = race.clone();
    thief.game.join(3);
    thief.game.pilots.get_mut(&3).unwrap().pos = thief.rush.core;
    thief.rush.armor = 0;
    thief.advance(STEP * 3);
    assert_eq!(thief.relays.rail, None);
    assert_eq!(thief.relays.twin, Some(1));
    assert!(thief.game.shots.is_empty());
}

#[test]
fn taking_rail_closes_cover_even_to_bolts_already_in_flight() {
    let mut race = Round::default();
    race.game.join(1);
    race.game.join(2);
    let wall = WALLS[0];
    let start = Point {
        x: wall.x - TILE,
        ..wall
    };
    let target = Point {
        x: wall.x + TILE,
        ..wall
    };
    race.game.pilots.get_mut(&1).unwrap().pos = start;
    race.relays.rail = Some(1);
    race.steer(1, Control { target, ..firing() });
    race.steer(1, Control::default());
    assert_eq!(race.game.shots.len(), 1);
    let mut denied = race.clone();
    denied.game.pilots.get_mut(&2).unwrap().pos = race.relays.stations().next().unwrap().0;
    denied.advance(STEP * 10);
    race.advance(STEP * 10);
    assert_eq!(denied.relays.rail, Some(2));
    assert!(denied.game.shots.is_empty());
    assert!(race.game.shots[0].pos.x > wall.x);
    race.game.pilots.get_mut(&1).unwrap().health = 1;
    race.game.shots.push(Bolt {
        owner: 2,
        pos: start,
        velocity: Point { x: UNIT, y: 0 },
    });
    race.advance(STEP * 11);
    assert_eq!(race.relays.rail, None);
    assert_eq!(race.game.pilots[&2].score, 1);
}

#[test]
fn warp_extends_the_preview_and_erases_only_hostile_shots_in_the_landing_zone() {
    let mut race = Round::default();
    race.game.join(1);
    race.relays.warp = Some(1);
    let target = Point {
        x: WIDTH,
        ..Point::CENTER
    };
    race.steer(1, Control { target, ..firing() });
    race.advance(STEP * BEAT * u64::from(SALVOS - 1));
    let to = race.landing(1).unwrap();
    assert_eq!(to.x, Point::CENTER.x + 2 * DASH);
    let mut ordinary = race.clone();
    ordinary.relays.warp = None;
    assert_eq!(ordinary.landing(1).unwrap().x, Point::CENTER.x + DASH);
    let bolt = |owner, pos| Bolt {
        owner,
        pos,
        velocity: Point { x: UNIT, y: 0 },
    };
    let far = Point {
        y: to.y - TILE - 1,
        ..to
    };
    race.game.shots = vec![bolt(1, to), bolt(2, to), bolt(2, far)];
    race.steer(1, Control::default());
    assert_eq!(race.game.pilots[&1].pos, to);
    assert_eq!(race.game.shots, [bolt(1, to), bolt(2, far)]);
}
