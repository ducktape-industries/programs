//! What someone in a call points at on a screen shared in it, as their `point/` track carries it:
//! the screen, by its sharer, and a mark over the picture. Each group is read by itself, so a line
//! begins one: someone who comes in later is sent the newest group and no other.
use borsh::{BorshDeserialize, BorshSerialize};

/// How far across and down the picture, each side counted from 0 to 65535.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Spot {
    pub across: u16,
    pub down: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Pointed {
    pub screen: u64,
    pub mark: Mark,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Mark {
    /// Off the picture.
    Away,
    /// The pointer alone.
    At(Spot),
    /// A line, the pointer at its end: the spots after the ones its group drew before.
    Drawn(Vec<Spot>),
}

impl Spot {
    pub fn at(across: f32, down: f32) -> Self {
        let counted = |share: f32| (share.clamp(0., 1.) * f32::from(u16::MAX)).round() as u16;
        Self {
            across: counted(across),
            down: counted(down),
        }
    }

    pub fn shares(self) -> (f32, f32) {
        let share = |counted: u16| f32::from(counted) / f32::from(u16::MAX);
        (share(self.across), share(self.down))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spot_is_the_same_share_of_a_picture_of_any_size() {
        let spot = Spot::at(0.25, 0.75);
        let (across, down) = spot.shares();
        for (width, height) in [(320., 180.), (3840., 2160.)] {
            assert!((across * width - 0.25 * width).abs() < 0.1);
            assert!((down * height - 0.75 * height).abs() < 0.1);
        }
        assert_eq!(Spot::at(0., 1.).shares(), (0., 1.));
    }

    #[test]
    fn outside_the_picture_is_its_edge() {
        assert_eq!(Spot::at(-0.2, 1.3), Spot::at(0., 1.));
        assert_eq!(Spot::at(f32::NAN, 0.), Spot::at(0., 0.));
    }
}
