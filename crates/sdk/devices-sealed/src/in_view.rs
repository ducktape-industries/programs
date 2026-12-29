//! How a view tells the account's last pass on this device.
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
