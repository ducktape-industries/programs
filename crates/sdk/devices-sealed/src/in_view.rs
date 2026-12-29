//! How a view tells the account's last pass on this device, and whether its person's press is still to
//! be used for the next.
use error::Error;
use view::design;
use view::methods::refusal;

/// How this device's last pass into its account ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Entering {
    #[default]
    Unread,
    Within,
    /// Another device of the account has to let it in, or its person's press.
    Waiting,
    /// This app keeps no member of a sealed group.
    Unsupported,
    Refused(String),
}

impl Entering {
    /// What a pass into the account answered.
    pub fn of(kept: &Result<bool, Error>) -> Entering {
        match kept {
            Ok(true) => Entering::Within,
            Ok(false) => Entering::Waiting,
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => Entering::Unsupported,
            Err(refused) => Entering::Refused(design::sentence(refused)),
        }
    }

    pub fn enrolled(&self) -> bool {
        matches!(self, Entering::Within | Entering::Waiting)
    }
}

/// The press that opened a program, which starts its account's group anew where this device waits for
/// another to let it in. It does so once: whoever starts the group lets the account's other devices in
/// again, and two open devices that each pressed as often as they waited would put each other out
/// without end.
#[derive(Debug, Default)]
pub struct Press {
    is_unused: bool,
}

impl Press {
    pub fn given() -> Self {
        Self { is_unused: true }
    }

    /// Whether a pass that ended so is to be run again with the press, which one that ended within its
    /// account has no more use for.
    pub fn is_used_by(&mut self, ended: &Entering) -> bool {
        let is_unused = self.is_unused;
        self.is_unused &= !ended.enrolled();
        is_unused & (*ended == Entering::Waiting)
    }
}
