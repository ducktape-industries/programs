//! What `harness` keeps of an encrypted direct conversation of one person and one agent. How the agent stands
//! in it is told by the `sealed-talk` trait.

/// The most bytes the notes of one encrypted conversation hold, as the agent wrote them.
pub const NOTES: usize = 16 * 1024;
