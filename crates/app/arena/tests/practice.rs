use arena::game::{Control, Point, STEP};
use arena::practice::{PLAYER, Practice, RIVALS};

#[test]
fn rivals_hunt_a_player_who_stands_still() {
    let mut practice = Practice::default();
    assert_eq!(practice.game.pilots.len(), 1 + RIVALS.len());
    practice.advance(10_000);
    let player = &practice.game.pilots[&PLAYER];
    assert!(player.knockout.is_some());
    assert_eq!(player.control, Control::default());
    let rivals: u64 = RIVALS.iter().map(|id| practice.game.pilots[id].score).sum();
    assert!(rivals >= 1);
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
    whole.advance(1_234);
    whole.steer(turn);
    whole.advance(20_000);
    let mut sampled = Practice::default();
    for tick in (0..1_234).step_by(7) {
        sampled.advance(tick);
    }
    sampled.advance(1_234);
    sampled.steer(turn);
    for tick in (1_234..20_000).step_by(16) {
        sampled.advance(tick);
    }
    sampled.advance(20_000);
    assert_eq!(whole, sampled);
    assert_eq!(whole.game.step, 20_000 / STEP);
}
