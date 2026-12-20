use arena::game::{Control, GOAL, Point, STEP, VALUE, Victory};
use arena::practice::{PLAYER, Practice, RIVALS};

#[test]
fn opening_solo_is_safe_until_the_first_action_then_rivals_pursue_distinct_targets() {
    let mut practice = Practice::default();
    let waiting = practice.clone();
    practice.advance(10_000);
    assert_eq!(practice, waiting);
    practice.steer(Control {
        horizontal: 1,
        ..Control::default()
    });
    practice.advance(STEP);
    let race = &practice.round;
    let pilots = &race.game.pilots;
    assert_eq!(pilots.len(), 1 + RIVALS.len());
    assert_eq!(pilots[&RIVALS[0]].control.target, race.rush.core);
    assert_eq!(pilots[&RIVALS[1]].control.target, Point::CENTER);
    assert_ne!(
        pilots[&RIVALS[0]].pos,
        waiting.round.game.pilots[&RIVALS[0]].pos
    );
}

#[test]
fn the_court_is_the_same_however_often_it_is_sampled() {
    let turn = Control {
        horizontal: 1,
        vertical: -1,
        target: Point::CENTER,
        pressed: true,
    };
    let mut whole = Practice::default();
    whole.steer(turn);
    whole.advance(1_234);
    whole.steer(Control::default());
    whole.advance(20_000);
    let mut sampled = Practice::default();
    sampled.steer(turn);
    for tick in (0..1_234).step_by(7) {
        sampled.advance(tick);
    }
    sampled.advance(1_234);
    sampled.steer(Control::default());
    for tick in (1_234..20_000).step_by(16) {
        sampled.advance(tick);
    }
    sampled.advance(20_000);
    assert_eq!(whole, sampled);
    assert!(whole.round.game.step > 0);
}

#[test]
fn a_winning_pickup_freezes_the_result_until_a_fresh_start() {
    let mut practice = Practice::default();
    let first = practice.round.rush.core;
    let ship = practice.round.game.pilots.get_mut(&PLAYER).unwrap();
    ship.pos = first;
    ship.score = GOAL - VALUE;
    practice.round.rush.armor = 0;
    practice.steer(Control {
        vertical: 1,
        ..Control::default()
    });
    practice.advance(1000);
    assert_eq!(practice.round.rush.champion, Some(Victory::Core(PLAYER)));
    let end = practice.clone();
    practice.steer(Control::default());
    practice.advance(u64::MAX);
    assert_eq!(practice, end);
    practice.rematch();
    assert_ne!(practice.round.rush.core, first);
    assert_eq!(practice.round.game.step, 0);
    assert!(practice.round.rush.champion.is_none());
    assert!(!practice.started);
}
