//! Display-only replay of outstanding local intents on the latest authority.
//! Original event ticks are recorded once; a newer receipt clock never remaps
//! an old host event timestamp. These rows never enter the authoritative map.
use town_contract::{Intent, Player, Pose, model};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimedIntent {
    pub tick: u64,
    pub intent: Intent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    OutOfOrder,
    Model(model::Error),
}
impl From<model::Error> for Error {
    fn from(error: model::Error) -> Self {
        Self::Model(error)
    }
}

/// The controller passes only still-pending requests in original input order.
/// An authoritative Left always wins: never synthesize a Joined/present row.
/// When authority overtakes a local event, apply it at the authority floor,
/// with zero invented travel for the missed interval. This is a prediction
/// policy, not a timestamp/position sent to the session leader.
pub fn rebase(authority: &Player, pending: &[TimedIntent]) -> Result<Player, Error> {
    authority.validate()?;
    let mut previous = None;
    for event in pending {
        event.intent.validate()?;
        if previous.is_some_and(|tick| event.tick < tick) {
            return Err(Error::OutOfOrder);
        }
        previous = Some(event.tick);
    }
    let mut player = *authority;
    if !player.present {
        return Ok(player);
    }
    for event in pending {
        let tick = event.tick.max(player.last_event_tick);
        let steered = model::transition(
            player.account,
            Some(player),
            tick,
            model::Event::Sent(event.intent),
        )?;
        player = steered.and_then(|write| write.player).unwrap_or(player);
    }
    Ok(player)
}

pub fn sample(
    authority: &Player,
    pending: &[TimedIntent],
    presentation_tick: u64,
) -> Result<Pose, Error> {
    let predicted = rebase(authority, pending)?;
    Ok(model::sample(
        &predicted,
        presentation_tick.max(predicted.last_event_tick),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use town::{Facing, Position, Vector};
    fn player() -> Player {
        model::transition(98, None, 0, model::Event::Joined)
            .unwrap()
            .and_then(|write| write.player)
            .unwrap()
    }
    fn right() -> Intent {
        Intent {
            vector: Vector { x: 1, y: 0 },
            facing: Some(Facing::Right),
        }
    }
    fn event(tick: u64, intent: Intent) -> TimedIntent {
        TimedIntent { tick, intent }
    }
    #[test]
    fn no_frame_short_tap_integrates_old_vector_then_stops() {
        let p = player();
        let pending = [event(10, right()), event(17, Intent::STOP)];
        let pose = sample(&p, &pending, 1000).unwrap();
        assert_eq!(
            pose.position.x,
            Position::SPAWN.x + 7 * model::AXIAL_PER_TICK
        );
        assert!(!pose.moving);
        assert_eq!(p, player());
    }
    #[test]
    fn pending_rebase_does_not_double_apply_acknowledged_movement() {
        let p = player();
        let authority = model::transition(98, Some(p), 10, model::Event::Sent(right()))
            .unwrap()
            .and_then(|write| write.player)
            .unwrap();
        let pending = [event(17, Intent::STOP)];
        assert_eq!(
            sample(&authority, &pending, 100).unwrap(),
            sample(&p, &[event(10, right()), event(17, Intent::STOP)], 100).unwrap()
        );
    }
    #[test]
    fn authority_overtakes_old_event_without_negative_or_invented_gap() {
        let p = player();
        let authority = model::transition(98, Some(p), 100, model::Event::Sent(Intent::STOP))
            .unwrap()
            .and_then(|write| write.player)
            .unwrap();
        let predicted = rebase(&authority, &[event(10, right()), event(17, Intent::STOP)]).unwrap();
        assert_eq!(predicted.anchor, Position::SPAWN);
        assert_eq!(predicted.last_event_tick, 100);
        assert_eq!(predicted.vector, Vector::ZERO);
    }
    #[test]
    fn original_event_ticks_do_not_depend_on_frame_partition() {
        let p = player();
        let pending = [
            event(10, right()),
            event(
                20,
                Intent {
                    vector: Vector { x: 1, y: -1 },
                    facing: Some(Facing::Up),
                },
            ),
        ];
        let expected = sample(&p, &pending, 1000).unwrap();
        for t in 20..1000 {
            sample(&p, &pending, t).unwrap();
        }
        assert_eq!(sample(&p, &pending, 1000).unwrap(), expected);
    }
    #[test]
    fn reset_reasserted_stop_can_stop_moving_checkpoint_immediately() {
        let p = model::transition(98, Some(player()), 0, model::Event::Sent(right()))
            .unwrap()
            .and_then(|write| write.player)
            .unwrap();
        let pose = sample(&p, &[event(50, Intent::STOP)], 100).unwrap();
        assert_eq!(
            pose.position.x,
            Position::SPAWN.x + 50 * model::AXIAL_PER_TICK
        );
        assert!(!pose.moving);
    }
    #[test]
    fn left_never_resurrects_even_with_pending_motion() {
        let p = Player {
            present: false,
            ..player()
        };
        let predicted = rebase(&p, &[event(20, right())]).unwrap();
        assert_eq!(predicted, p);
        assert!(!sample(&p, &[event(20, right())], 100).unwrap().present);
    }
    #[test]
    fn invalid_or_out_of_order_events_fail_before_prediction() {
        let p = player();
        assert_eq!(
            rebase(&p, &[event(20, right()), event(19, Intent::STOP)]),
            Err(Error::OutOfOrder)
        );
        let bad = Intent {
            vector: Vector { x: 2, y: 0 },
            facing: Some(Facing::Right),
        };
        assert_eq!(
            rebase(&p, &[event(1, right()), event(2, bad)]),
            Err(Error::Model(model::Error::InvalidVector))
        );
        assert_eq!(p, player());
    }
    #[test]
    fn equal_ticks_huge_gaps_and_blocked_motion_use_shared_integer_rules() {
        let p = player();
        assert_eq!(
            sample(&p, &[event(1, right()), event(1, Intent::STOP)], 100)
                .unwrap()
                .position,
            Position::SPAWN
        );
        let pose = sample(&p, &[event(0, right())], u64::MAX).unwrap();
        assert_eq!(pose.position.x, model::RIGHT);
        assert!(!pose.moving);
    }
}
