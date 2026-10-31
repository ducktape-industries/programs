use crate::movement::{BOTTOM, Direction, Hero, LEFT, RIGHT, STEP, TOP};
use std::time::Duration;

pub(crate) const WALK_SPEED: f64 = 192.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkKey {
    Down,
    Left,
    Right,
    Up,
    S,
    A,
    D,
    W,
}

impl WalkKey {
    fn from_key(key: &str) -> Option<Self> {
        match key {
            "down" => Some(Self::Down),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "up" => Some(Self::Up),
            "s" | "S" => Some(Self::S),
            "a" | "A" => Some(Self::A),
            "d" | "D" => Some(Self::D),
            "w" | "W" => Some(Self::W),
            _ => None,
        }
    }

    fn direction(self) -> Direction {
        match self {
            Self::Down | Self::S => Direction::Down,
            Self::Left | Self::A => Direction::Left,
            Self::Right | Self::D => Direction::Right,
            Self::Up | Self::W => Direction::Up,
        }
    }
}

#[derive(Default)]
pub(crate) struct Walking {
    held: Vec<WalkKey>,
    distance_since_pose: f64,
    precise_position: Option<(f64, f64)>,
    last_at_micros: Option<u64>,
}

impl Walking {
    pub(crate) fn press(&mut self, key: &str, repeated: bool) -> bool {
        if repeated {
            return false;
        }
        let Some(key) = WalkKey::from_key(key) else {
            return false;
        };
        if self.held.contains(&key) {
            return false;
        }
        self.held.push(key);
        true
    }

    pub(crate) fn release(&mut self, key: &str) -> bool {
        let Some(key) = WalkKey::from_key(key) else {
            return false;
        };
        let before = self.held.len();
        self.held.retain(|held| *held != key);
        before != self.held.len()
    }

    pub(crate) fn cancel(&mut self) {
        self.held.clear();
        self.last_at_micros = None;
    }

    pub(crate) fn vector(&self) -> (i8, i8) {
        let mut directions = [false; 4];
        for key in &self.held {
            directions[key.direction().index()] = true;
        }
        let has = |direction: Direction| i8::from(directions[direction.index()]);
        (
            has(Direction::Right) - has(Direction::Left),
            has(Direction::Down) - has(Direction::Up),
        )
    }

    pub(crate) fn direction(&self) -> Option<Direction> {
        let (x, y) = self.vector();
        self.held
            .iter()
            .rev()
            .map(|key| key.direction())
            .find(|direction| match direction {
                Direction::Left => x < 0,
                Direction::Right => x > 0,
                Direction::Up => y < 0,
                Direction::Down => y > 0,
            })
    }

    pub(crate) fn can_move(&self, hero: &Hero) -> bool {
        let (x, y) = self.vector();
        let horizontal = (x < 0 && hero.x > LEFT) || (x > 0 && hero.x < RIGHT);
        let vertical = (y < 0 && hero.y > TOP) || (y > 0 && hero.y < BOTTOM);
        horizontal || vertical
    }

    pub(crate) fn face(&self, hero: &mut Hero) -> bool {
        let Some(direction) = self.direction() else {
            return false;
        };
        let changed = hero.direction != direction;
        hero.direction = direction;
        changed
    }

    /// Integrate the current vector before applying an input change at this time.
    /// Input and display frames share the host's monotonic clock. A late sample
    /// cannot rewind that clock and count the same interval a second time.
    pub(crate) fn advance_to(&mut self, hero: &mut Hero, at_micros: u64) -> bool {
        let Some(previous) = self.last_at_micros else {
            self.last_at_micros = Some(at_micros);
            return false;
        };
        if at_micros <= previous {
            return false;
        }
        self.last_at_micros = Some(at_micros);
        self.advance(hero, Duration::from_micros(at_micros - previous))
    }

    pub(crate) fn advance(&mut self, hero: &mut Hero, elapsed: Duration) -> bool {
        if self.vector() == (0, 0) {
            return false;
        }
        let before = *hero;
        self.face(hero);
        let position = self
            .precise_position
            .filter(|(x, y)| (*x as f32, *y as f32) == (hero.x, hero.y))
            .unwrap_or((f64::from(hero.x), f64::from(hero.y)));
        let distance = WALK_SPEED * elapsed.as_secs_f64();
        let (position, travelled) = hero.travel_from(self.vector(), position, distance);
        self.precise_position = Some(position);
        self.distance_since_pose += travelled;
        let poses = ((self.distance_since_pose + 1e-9) / f64::from(STEP)).floor();
        self.distance_since_pose = (self.distance_since_pose - poses * f64::from(STEP)).max(0.);
        hero.frame = (hero.frame + (poses % 4.) as usize) % 4;
        *hero != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_travel_clamps_and_stops_the_pose_at_every_edge() {
        for (key, x, y, end_x, end_y) in [
            ("left", LEFT + 3., 640., LEFT, 640.),
            ("right", RIGHT - 3., 640., RIGHT, 640.),
            ("up", 960., TOP + 3., 960., TOP),
            ("down", 960., BOTTOM - 3., 960., BOTTOM),
        ] {
            let mut hero = Hero {
                x,
                y,
                frame: 2,
                ..Hero::default()
            };
            let mut walking = Walking::default();
            walking.press(key, false);
            assert!(walking.advance(&mut hero, Duration::from_secs(1)));
            assert_eq!((hero.x, hero.y, hero.frame), (end_x, end_y, 2));
            assert!(!walking.can_move(&hero));
            let stopped = hero;
            assert!(!walking.advance(&mut hero, Duration::from_secs(1)));
            assert_eq!(hero, stopped);
        }
    }

    #[test]
    fn one_press_continues_without_os_repeat() {
        let mut hero = Hero::default();
        let mut walking = Walking::default();
        assert!(walking.press("right", false));
        for _ in 0..10 {
            assert!(walking.advance(&mut hero, Duration::from_millis(10)));
        }
        assert!((hero.x - 979.2).abs() < 0.001);
        assert_eq!(hero.frame, 1);
        assert!(walking.release("right"));
        let stopped = hero;
        assert!(!walking.advance(&mut hero, Duration::from_secs(1)));
        assert_eq!(hero, stopped);
    }

    #[test]
    fn repeats_and_duplicate_presses_never_change_facing_or_vector() {
        let mut walking = Walking::default();
        assert!(walking.press("left", false));
        assert!(walking.press("up", false));
        assert!(!walking.press("left", true));
        assert!(!walking.press("left", false));
        assert_eq!(walking.direction(), Some(Direction::Up));
        assert_eq!(walking.vector(), (-1, -1));
        assert!(walking.release("up"));
        assert_eq!(walking.direction(), Some(Direction::Left));
        assert!(walking.release("left"));
        assert_eq!(walking.direction(), None);
        assert!(!walking.press("left", true));
        assert_eq!(walking.direction(), None);
    }

    #[test]
    fn aliases_are_separate_keys_but_never_add_weight_to_an_axis() {
        let mut walking = Walking::default();
        walking.press("A", false);
        walking.press("left", false);
        assert_eq!(walking.vector(), (-1, 0));
        walking.press("right", false);
        assert_eq!(walking.vector(), (0, 0));
        assert_eq!(walking.direction(), None);
        assert!(walking.release("a"));
        assert_eq!(walking.vector(), (0, 0));
        assert!(walking.release("left"));
        assert_eq!(walking.vector(), (1, 0));
        assert!(walking.release("right"));
        assert_eq!(walking.direction(), None);
        assert!(!walking.press("enter", false));
    }

    #[test]
    fn opposite_directions_cancel_per_axis_for_all_key_combinations() {
        let keys = ["left", "right", "up", "down", "a", "d", "w", "s"];
        for mask in 0_u16..256 {
            let mut walking = Walking::default();
            for (index, key) in keys.iter().enumerate() {
                if mask & (1 << index) != 0 {
                    walking.press(key, false);
                }
            }
            let present =
                |a: usize, b: usize| i8::from(mask & ((1_u16 << a) | (1_u16 << b)) != 0_u16);
            assert_eq!(
                walking.vector(),
                (present(1, 5) - present(0, 4), present(3, 7) - present(2, 6))
            );
        }
    }

    #[test]
    fn all_four_diagonals_have_the_same_speed_as_straight_walking() {
        for (horizontal, vertical, sign_x, sign_y) in [
            ("left", "up", -1., -1.),
            ("left", "down", -1., 1.),
            ("right", "up", 1., -1.),
            ("right", "down", 1., 1.),
        ] {
            let mut hero = Hero::default();
            let mut walking = Walking::default();
            walking.press(horizontal, false);
            walking.press(vertical, false);
            walking.advance(&mut hero, Duration::from_millis(100));
            let dx = f64::from(hero.x) - 960.;
            let dy = f64::from(hero.y) - 640.;
            assert!((dx.hypot(dy) - 19.2).abs() < 0.001);
            assert_eq!((dx.signum(), dy.signum()), (sign_x, sign_y));
            assert_eq!(hero.frame, 1);
            assert_eq!(
                hero.direction,
                WalkKey::from_key(vertical).unwrap().direction()
            );
        }
    }

    #[test]
    fn cancellation_stops_and_late_os_repeat_cannot_restart() {
        let mut hero = Hero::default();
        let mut walking = Walking::default();
        walking.press("left", false);
        walking.press("up", false);
        walking.advance(&mut hero, Duration::from_millis(20));
        walking.cancel();
        let stopped = hero;
        assert!(!walking.advance(&mut hero, Duration::from_secs(10)));
        assert!(!walking.press("up", true));
        assert_eq!(walking.direction(), None);
        assert_eq!(hero, stopped);
    }

    #[test]
    fn equal_elapsed_time_has_equal_straight_and_diagonal_speed_and_pose() {
        for keys in [&["right"][..], &["right", "up"][..]] {
            let mut results = Vec::new();
            for frames in [30, 60, 120, 144] {
                let mut hero = Hero::default();
                let mut walking = Walking::default();
                for key in keys {
                    walking.press(key, false);
                }
                for index in 0..frames {
                    let start = 1_000_000_000_u64 * index / frames;
                    let end = 1_000_000_000_u64 * (index + 1) / frames;
                    walking.advance(&mut hero, Duration::from_nanos(end - start));
                }
                let dx = f64::from(hero.x) - 960.;
                let dy = f64::from(hero.y) - 640.;
                assert!((dx.hypot(dy) - WALK_SPEED).abs() < 0.01);
                results.push(hero);
            }
            assert!(results.iter().all(|hero| hero.frame == results[0].frame));
        }
    }

    #[test]
    fn diagonal_edge_slide_and_pose_are_independent_of_frame_partition() {
        let mut results = Vec::new();
        for frames in [1, 10, 100] {
            let mut hero = Hero {
                x: RIGHT - 3.,
                ..Hero::default()
            };
            let mut walking = Walking::default();
            walking.press("right", false);
            walking.press("up", false);
            for _ in 0..frames {
                walking.advance(&mut hero, Duration::from_millis(1000 / frames));
            }
            assert_eq!(hero.x, RIGHT);
            assert!((f64::from(hero.y) - (640. - WALK_SPEED / 2_f64.sqrt())).abs() < 0.001);
            assert!(walking.can_move(&hero));
            results.push((hero, walking.distance_since_pose));
        }
        for (hero, phase) in &results {
            assert_eq!(hero.frame, results[0].0.frame);
            assert!((phase - results[0].1).abs() < 1e-7);
        }
    }

    #[test]
    fn corner_stops_pose_and_frames_but_releasing_into_a_free_axis_resumes() {
        let mut hero = Hero {
            x: RIGHT,
            y: TOP,
            frame: 2,
            ..Hero::default()
        };
        let mut walking = Walking::default();
        walking.press("right", false);
        walking.press("up", false);
        walking.face(&mut hero);
        assert!(!walking.can_move(&hero));
        assert!(!walking.advance(&mut hero, Duration::MAX));
        assert_eq!(hero.frame, 2);
        walking.press("left", false);
        assert!(!walking.can_move(&hero));
        walking.release("right");
        assert!(walking.can_move(&hero));
        walking.advance(&mut hero, Duration::from_millis(100));
        assert!(hero.x < RIGHT);
        assert_eq!(hero.y, TOP);
    }

    #[test]
    fn a_subframe_tap_travels_for_its_actual_hold_duration() {
        let mut walking = Walking::default();
        let mut hero = Hero::default();
        assert!(!walking.advance_to(&mut hero, 1_000_000));
        walking.press("right", false);
        assert!(walking.advance_to(&mut hero, 1_005_000));
        walking.release("right");
        assert!((hero.x - 960.96).abs() < 0.001);
        let stopped = hero;
        assert!(!walking.advance_to(&mut hero, 9_000_000));
        assert_eq!(hero, stopped);
    }

    #[test]
    fn input_changes_split_straight_diagonal_and_straight_intervals_without_a_frame() {
        let mut walking = Walking::default();
        let mut hero = Hero::default();
        walking.advance_to(&mut hero, 1_000_000);
        walking.press("d", false);
        walking.advance_to(&mut hero, 1_010_000);
        walking.press("w", false);
        walking.advance_to(&mut hero, 1_020_000);
        walking.release("d");
        walking.advance_to(&mut hero, 1_030_000);
        walking.release("w");
        let component = 1.92 / 2_f64.sqrt();
        assert!((f64::from(hero.x) - (960. + 1.92 + component)).abs() < 0.001);
        assert!((f64::from(hero.y) - (640. - component - 1.92)).abs() < 0.001);
        assert_eq!(walking.vector(), (0, 0));
    }

    #[test]
    fn timestamped_input_path_is_independent_of_display_frame_partition() {
        let mut results = Vec::new();
        for samples in [0, 1, 3, 11] {
            let mut walking = Walking::default();
            let mut hero = Hero::default();
            for (at, key, down) in [
                (1_000_000, "d", true),
                (1_100_000, "w", true),
                (1_200_000, "d", false),
                (1_300_000, "w", false),
            ] {
                walking.advance_to(&mut hero, at);
                if down {
                    walking.press(key, false);
                } else {
                    walking.release(key);
                }
                for n in 1..=samples {
                    walking.advance_to(&mut hero, at + 100_000 * n / (samples + 1));
                }
            }
            results.push((hero, walking.distance_since_pose));
        }
        for (hero, phase) in &results {
            assert_eq!(*hero, results[0].0);
            assert!((phase - results[0].1).abs() < 1e-7);
        }
    }

    #[test]
    fn release_cancel_and_repress_never_charge_idle_time_to_the_new_key() {
        let mut walking = Walking::default();
        let mut hero = Hero::default();
        walking.advance_to(&mut hero, 1_000_000);
        walking.press("right", false);
        walking.advance_to(&mut hero, 1_010_000);
        walking.release("right");
        walking.advance_to(&mut hero, 10_000_000);
        walking.press("right", false);
        walking.advance_to(&mut hero, 10_010_000);
        assert!((hero.x - 963.84).abs() < 0.001);
        walking.cancel();
        // A new attachment/clock after cancellation is anchored, never replayed.
        walking.advance_to(&mut hero, 500);
        walking.press("left", false);
        walking.advance_to(&mut hero, 10_500);
        assert!((hero.x - 961.92).abs() < 0.001);
    }

    #[test]
    fn equal_or_late_timestamps_do_not_rewind_or_double_count_time() {
        let mut walking = Walking::default();
        let mut hero = Hero::default();
        walking.advance_to(&mut hero, 10_000);
        walking.press("right", false);
        walking.advance_to(&mut hero, 20_000);
        let before = hero;
        assert!(!walking.advance_to(&mut hero, 20_000));
        assert!(!walking.advance_to(&mut hero, 15_000));
        assert_eq!(hero, before);
        walking.advance_to(&mut hero, 30_000);
        assert!((hero.x - 963.84).abs() < 0.001);
    }
}
