//! The duck of the launch poster, which an agent with no picture of its own wears: a whole picture
//! per look. Awake, shut and startled differ in the eyes and the bill alone, so one laid over
//! another changes nothing else. The ones that bring no ground of their own stand on [`PAPER`].
use crate::{Color, hex};

/// The poster's paper.
pub const PAPER: Color = hex(0xFCE5CD);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    Awake,
    Shut,
    Startled,
    /// [`Look::Shut`] with its head down by [`NOD`], to stand on [`Look::Night`].
    Asleep,
    /// The night it sleeps in, with no duck.
    Night,
    /// Waiting for a person's answer, on a ground of its own.
    Asking,
    /// Its work just done, on a ground of its own.
    Glad,
    /// Its work failed, on a ground of its own.
    Stuck,
}

pub const fn picture(look: Look) -> &'static [u8] {
    match look {
        Look::Awake => include_bytes!("../assets/duck/awake.webp"),
        Look::Shut => include_bytes!("../assets/duck/shut.webp"),
        Look::Startled => include_bytes!("../assets/duck/startled.webp"),
        Look::Asleep => include_bytes!("../assets/duck/asleep.webp"),
        Look::Night => include_bytes!("../assets/duck/night.webp"),
        Look::Asking => include_bytes!("../assets/duck/asking.webp"),
        Look::Glad => include_bytes!("../assets/duck/glad.webp"),
        Look::Stuck => include_bytes!("../assets/duck/stuck.webp"),
    }
}

/// A head going down: turned clockwise about `neck`, then sunk; lengths are shares of the side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nod {
    pub turns: f32,
    pub neck: [f32; 2],
    pub sinks: f32,
}

pub const NOD: Nod = Nod {
    turns: 15. / 360.,
    neck: [78. / 180., 101. / 180.],
    sinks: 8. / 180.,
};

impl Nod {
    /// The head down, as a turn about its middle and a move after it in shares of the side.
    pub fn done(self) -> (f32, [f32; 2]) {
        let (sin, cos) = (self.turns * std::f32::consts::TAU).sin_cos();
        let [x, y] = self.neck.map(|at| at - 0.5);
        let carried = [cos * x - sin * y, sin * x + cos * y];
        (self.turns, [x - carried[0], y - carried[1] + self.sinks])
    }

    /// What puts back up a head that is down.
    pub fn undone(self) -> (f32, [f32; 2]) {
        let (sin, cos) = (self.turns * std::f32::consts::TAU).sin_cos();
        let neck = self.neck.map(|at| at - 0.5);
        let [x, y] = [neck[0], neck[1] + self.sinks];
        let back = [cos * x + sin * y, cos * y - sin * x];
        (-self.turns, [neck[0] - back[0], neck[1] - back[1]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned(at: [f32; 2], about: [f32; 2], turns: f32) -> [f32; 2] {
        let (sin, cos) = (turns * std::f32::consts::TAU).sin_cos();
        let [x, y] = [at[0] - about[0], at[1] - about[1]];
        [cos * x - sin * y + about[0], sin * x + cos * y + about[1]]
    }

    #[test]
    fn a_nod_undone_puts_every_point_back() {
        let (turns, by) = NOD.undone();
        for at in [[0.1, 0.2], [0.5, 0.5], [0.9, 0.7]] {
            let [x, y] = turned(at, NOD.neck, NOD.turns);
            let [x, y] = turned([x, y + NOD.sinks], [0.5, 0.5], turns);
            let back = [x + by[0], y + by[1]];
            let far = |axis: usize| (back[axis] - at[axis]).abs();
            assert!(far(0) < 1e-5 && far(1) < 1e-5, "{at:?} {back:?}");
        }
    }

    #[test]
    fn a_nod_done_puts_every_point_where_a_turn_about_the_neck_does() {
        let (turns, by) = NOD.done();
        for at in [[0.1, 0.2], [0.5, 0.5], [0.9, 0.7]] {
            let [x, y] = turned(at, NOD.neck, NOD.turns);
            let down = [x, y + NOD.sinks];
            let [x, y] = turned(at, [0.5, 0.5], turns);
            let done = [x + by[0], y + by[1]];
            let far = |axis: usize| (done[axis] - down[axis]).abs();
            assert!(far(0) < 1e-5 && far(1) < 1e-5, "{at:?} {done:?}");
        }
    }
}
