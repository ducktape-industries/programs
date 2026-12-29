//! The `transcripts` trait: what a recording says, written down and kept once for everyone. A sound
//! is its file's bytes, named by the blobs that hold them in order.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask, filled_by};
pub use program::{BlobId, Error, ExecCtx, QueryCtx};

program::within!("transcripts");

/// The key in a file's meta that marks it as a voice someone recorded: how long it is, in
/// milliseconds.
pub const SOUND_MS: &str = "sound.ms";

/// What became of writing a sound down.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Said {
    /// A computer hears it, or will once it is done with the ones before.
    Writing = 0,
    /// The words a computer heard, which may be wrong: the sound is what was said.
    Words(String) = 1,
    /// Nobody speaks in it.
    Nothing = 2,
    /// Why it has no words, until someone asks for it again.
    Unwritten(String) = 3,
    /// It has no words, and no computer of this network writes sounds down: nobody waits for them,
    /// and asking again brings none until a computer does.
    Off = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Have a sound written down, or tried again where it could not be. A caller that awaits is
    /// answered once it is over, with what became of it (`Open<Said>`). Any other names `tell`, the
    /// bytes of an op of its own up to that `Open<Said>`: it is sent the two once it is over, and
    /// again each time a sound that could not be written down is tried again.
    Write {
        sound: Vec<BlobId>,
        tell: Option<Vec<u8>>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What each sound says, in the order asked, or nothing for one nobody asked to have written.
    Said { sounds: Vec<Vec<BlobId>> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Said(Vec<Option<Open<Said>>>) = 0,
}

pub trait Transcripts {
    fn write(ctx: &ExecCtx, sound: Vec<BlobId>, tell: Option<Vec<u8>>) -> Result<(), Error>;

    fn said(ctx: &QueryCtx, sounds: Vec<Vec<BlobId>>) -> Result<Vec<Option<Open<Said>>>, Error>;
}

pub fn take<T: Transcripts>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Write { sound, tell } => T::write(ctx, sound, tell),
    }
}

pub fn answer<T: Transcripts>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Said { sounds } => T::said(ctx, sounds).map(Reply::Said),
    }
}

/// What each sound says, in the order asked; a network that seats no program at the role writes none
/// down, as one with no computer for it does.
pub fn said(ctx: &QueryCtx, sounds: Vec<Vec<BlobId>>) -> Result<Vec<Option<Open<Said>>>, Error> {
    if filled_by::<Op>(ctx).is_none() {
        return Ok(vec![Some(Said::Off.into()); sounds.len()]);
    }
    let Reply::Said(said) = ask::<Op>(ctx, &Query::Said { sounds })?;
    Ok(said)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
