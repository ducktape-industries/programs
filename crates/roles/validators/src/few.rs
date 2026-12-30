//! What a vote that leaves few validators risks. One is enough until [`LOSES_TWO_AND_SPARES_ONE`] could
//! validate: two or three stop whenever one is off, and four that lose one for good, or five that lose two,
//! are three.

/// How many validators a network has from which it goes on with one of them away.
pub const GOES_ON_WITH_ONE_AWAY: usize = 4;

/// How many validators a network is better run by.
pub const LOSES_TWO_AND_SPARES_ONE: usize = GOES_ON_WITH_ONE_AWAY + 2;

/// More than one validator, and fewer than are enough. The network goes on with one of them off until
/// `spare` are lost for good and voted out: those left all have to be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Few {
    pub validators: usize,
    pub spare: usize,
}

impl Few {
    pub fn of(validators: usize) -> Option<Self> {
        let is_few = (2..LOSES_TWO_AND_SPARES_ONE).contains(&validators);
        is_few.then(|| Self {
            validators,
            spare: validators.saturating_sub(GOES_ON_WITH_ONE_AWAY - 1),
        })
    }

    pub fn left(&self) -> usize {
        self.validators - self.spare
    }
}
