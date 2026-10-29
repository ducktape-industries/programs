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
    pub(crate) fn index(self) -> usize {
        match self {
            Self::Down => 0,
            Self::Left => 1,
            Self::Right => 2,
            Self::Up => 3,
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
    pub(crate) fn travel_from(
        &mut self,
        vector: (i8, i8),
        position: (f64, f64),
        distance: f64,
    ) -> ((f64, f64), f64) {
        let (x, y) = position;
        let (vx, vy) = (f64::from(vector.0), f64::from(vector.1));
        let length = vx.hypot(vy);
        if length == 0. {
            return (position, 0.);
        }
        let next_x = (x + distance * vx / length).clamp(f64::from(LEFT), f64::from(RIGHT));
        let next_y = (y + distance * vy / length).clamp(f64::from(TOP), f64::from(BOTTOM));
        self.x = next_x as f32;
        self.y = next_y as f32;
        let dx = (next_x - x).abs();
        let dy = (next_y - y).abs();
        let diagonal = dx.min(dy);
        let travelled = diagonal * 2_f64.sqrt() + (dx - dy).abs();
        ((next_x, next_y), travelled)
    }

    pub(crate) fn normalize(&mut self) {
        self.x = self.x.clamp(LEFT, RIGHT);
        self.y = self.y.clamp(TOP, BOTTOM);
        self.frame %= 4;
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
