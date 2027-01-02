//! What email's view and its carriers share: sealing a mail to a mailbox and to a carrier, opening
//! it again, reading one as it arrived, and the page its words are laid out on.
#[cfg(feature = "reading")]
pub mod page;
#[cfg(feature = "reading")]
pub mod reading;
pub mod sealing;
