use serde::{Deserialize, Serialize};

pub(crate) const WORLD_WIDTH: f32 = 1920.;
pub(crate) const WORLD_HEIGHT: f32 = 1280.;
pub(crate) const STEP: f32 = 16.;
pub(crate) const HERO_SIZE: f32 = 96.;
pub(crate) const FOOT_LINE: f32 = 0.95;
pub(crate) const LEFT: f32 = 32.;
pub(crate) const RIGHT: f32 = WORLD_WIDTH - LEFT;
pub(crate) const TOP: f32 = HERO_SIZE;
pub(crate) const BOTTOM: f32 = WORLD_HEIGHT;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Direction {
    #[default]
    Down,
    Left,
    Right,
    Up,
}

impl Direction {
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "down" | "s" | "S" => Some(Self::Down),
            "left" | "a" | "A" => Some(Self::Left),
            "right" | "d" | "D" => Some(Self::Right),
            "up" | "w" | "W" => Some(Self::Up),
            _ => None,
        }
    }

    pub(crate) fn index(self) -> usize {
        match self {
            Self::Down => 0,
            Self::Left => 1,
            Self::Right => 2,
            Self::Up => 3,
        }
    }

    fn delta(self) -> (f32, f32) {
        match self {
            Self::Down => (0., STEP),
            Self::Left => (-STEP, 0.),
            Self::Right => (STEP, 0.),
            Self::Up => (0., -STEP),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Hero {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) direction: Direction,
    pub(crate) frame: usize,
}

impl Default for Hero {
    fn default() -> Self {
        Self {
            x: WORLD_WIDTH / 2.,
            y: WORLD_HEIGHT / 2.,
            direction: Direction::Down,
            frame: 0,
        }
    }
}

impl Hero {
    pub(crate) fn normalize(&mut self) {
        self.x = self.x.clamp(LEFT, RIGHT);
        self.y = self.y.clamp(TOP, BOTTOM);
        self.frame %= 4;
    }

    pub(crate) fn step(&mut self, direction: Direction) -> bool {
        let before = *self;
        let (dx, dy) = direction.delta();
        self.direction = direction;
        self.x = (self.x + dx).clamp(LEFT, RIGHT);
        self.y = (self.y + dy).clamp(TOP, BOTTOM);
        let moved = self.x != before.x || self.y != before.y;
        if moved {
            self.frame = (self.frame + 1) % 4;
        }
        *self != before
    }
}

pub(crate) fn camera_axis(viewport: f32, world: f32, at: f32) -> f32 {
    if viewport >= world {
        return ((world - viewport) / 2.).round();
    }
    let far_edge = (world - viewport).floor();
    (at - viewport / 2.).clamp(0., far_edge).round()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_bounds_are_steps_from_the_start() {
        let start = Hero::default();
        for distance in [
            start.x - LEFT,
            RIGHT - start.x,
            start.y - TOP,
            BOTTOM - start.y,
        ] {
            assert_eq!(distance % STEP, 0.);
        }
    }

    #[test]
    fn each_input_moves_once_and_cycles_the_shared_phase() {
        let mut hero = Hero::default();
        for (direction, x, y, frame) in [
            (Direction::Left, 944., 640., 1),
            (Direction::Up, 944., 624., 2),
            (Direction::Right, 960., 624., 3),
            (Direction::Down, 960., 640., 0),
        ] {
            assert!(hero.step(direction));
            assert_eq!(
                hero,
                Hero {
                    x,
                    y,
                    direction,
                    frame
                }
            );
        }
    }

    #[test]
    fn every_blocked_edge_turns_without_advancing_the_phase() {
        for (direction, x, y) in [
            (Direction::Left, LEFT, 640.),
            (Direction::Right, RIGHT, 640.),
            (Direction::Up, 960., TOP),
            (Direction::Down, 960., BOTTOM),
        ] {
            let mut hero = Hero {
                x,
                y,
                direction: Direction::Left,
                frame: 2,
            };
            hero.step(direction);
            assert_eq!(
                hero,
                Hero {
                    x,
                    y,
                    direction,
                    frame: 2
                }
            );
            assert!(!hero.step(direction));
        }
    }

    #[test]
    fn an_off_grid_partial_step_reaches_the_edge_and_advances_once() {
        for (direction, x, y, end_x, end_y) in [
            (Direction::Left, LEFT + 3., 640., LEFT, 640.),
            (Direction::Right, RIGHT - 3., 640., RIGHT, 640.),
            (Direction::Up, 960., TOP + 3., 960., TOP),
            (Direction::Down, 960., BOTTOM - 3., 960., BOTTOM),
        ] {
            let mut hero = Hero {
                x,
                y,
                direction,
                frame: 2,
            };
            hero.step(direction);
            assert_eq!((hero.x, hero.y, hero.frame), (end_x, end_y, 3));
            assert!(!hero.step(direction));
        }
    }

    #[test]
    fn every_direction_eventually_stops_at_its_bound() {
        for (direction, end_x, end_y) in [
            (Direction::Left, LEFT, 640.),
            (Direction::Right, RIGHT, 640.),
            (Direction::Up, 960., TOP),
            (Direction::Down, 960., BOTTOM),
        ] {
            let mut hero = Hero::default();
            for _ in 0..200 {
                hero.step(direction);
            }
            assert_eq!((hero.x, hero.y), (end_x, end_y));
        }
    }

    #[test]
    fn camera_follows_clamps_and_centres_when_the_pane_outgrows_the_world() {
        assert_eq!(camera_axis(1100., WORLD_WIDTH, 960.), 410.);
        assert_eq!(camera_axis(1100., WORLD_WIDTH, LEFT), 0.);
        assert_eq!(camera_axis(1100., WORLD_WIDTH, RIGHT), 820.);
        assert_eq!(camera_axis(1920., WORLD_WIDTH, LEFT), 0.);
        assert_eq!(camera_axis(2000., WORLD_WIDTH, LEFT), -40.);
        assert_eq!(camera_axis(2000., WORLD_WIDTH, RIGHT), -40.);
        assert_eq!(camera_axis(1280., WORLD_HEIGHT, TOP), 0.);
        assert_eq!(camera_axis(1400., WORLD_HEIGHT, TOP), -60.);
    }

    #[test]
    fn camera_rounding_never_crosses_a_fractional_far_edge() {
        for viewport in [390., 390.2, 390.6, 1100.5, 1919.6] {
            let offset = camera_axis(viewport, WORLD_WIDTH, RIGHT);
            assert_eq!(offset.fract(), 0.);
            assert!(offset >= 0.);
            assert!(offset <= WORLD_WIDTH - viewport);
        }
        assert_eq!(camera_axis(1921., WORLD_WIDTH, 960.), -1.);
    }
}
