//! The kinds of speech's things that other programs name: a ring, which the notifications role is
//! told of, and a session, whose conversation holds a call made from a direct room, or from a
//! huddle in an encrypted one.
use conversations_contract::Resource;

pub const RING: &str = "ring";

pub const SESSION: &str = "session";

pub fn place(session: &str) -> Resource {
    Resource::new(crate::PROGRAM, SESSION, session)
}
