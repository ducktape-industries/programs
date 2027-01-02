//! The duck's nod as a turn about its picture's middle, which is how a pose turns.

/// A head going down: turned clockwise about `neck`, then sunk; lengths are shares of the side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Nod {
    pub(crate) turns: f32,
    pub(crate) neck: [f32; 2],
    pub(crate) sinks: f32,
}

impl Nod {
    /// The head down, as a turn about its middle and a move after it in shares of the side.
    pub(crate) fn done(self) -> (f32, [f32; 2]) {
        let (sin, cos) = (self.turns * std::f32::consts::TAU).sin_cos();
        let [x, y] = self.neck.map(|at| at - 0.5);
        let carried = [cos * x - sin * y, sin * x + cos * y];
        (self.turns, [x - carried[0], y - carried[1] + self.sinks])
    }

    /// What puts back up a head that is down.
    pub(crate) fn undone(self) -> (f32, [f32; 2]) {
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

    const NOD: Nod = Nod {
        turns: 15. / 360.,
        neck: [78. / 180., 101. / 180.],
        sinks: 8. / 180.,
    };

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
