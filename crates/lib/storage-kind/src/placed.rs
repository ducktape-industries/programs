//! The placed side: it tries its place as one is set and as it loads, and answers each node that asks
//! for a body, to have some or to delete some. It starts nothing by itself and keeps no list.
mod asked;
mod hosted;
mod object;
mod standing;

use std::marker::PhantomData;
use std::rc::Rc;

use abi::role::halo::{Arrived, Event, FollowAsk, Heads, Seeding};
use abi::stowed::Stowed;
use blob::contract::storage::{Kept as Custody, Label, Standing};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};
use storage_words::Op;

#[cfg(test)]
pub(crate) use asked::{answered, batches};
use hosted::Hosted;
#[cfg(test)]
pub(crate) use object::{LABEL, framed, name_of};
#[cfg(test)]
pub(crate) use standing::says;
pub(crate) use standing::tried;

use crate::chain::{Kept, PLACES};

const PLACE: u32 = 1;

/// Why a place did not do as asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nothing can be asked of the place now.
    Place(String),
    /// The place works, and will not have this one object.
    Object(String),
}

impl Trouble {
    pub fn why(self) -> String {
        match self {
            Trouble::Place(why) | Trouble::Object(why) => why,
        }
    }
}

/// The objects of one place, by names of letters, digits, `-`, `.` and `/`.
#[allow(async_fn_in_trait)]
pub trait Bodies {
    /// Writes the object whole, in place of what had its name, and answers once it outlives the
    /// place losing power.
    async fn put(&self, name: &str, bytes: Vec<u8>) -> Result<(), Trouble>;
    async fn get(&self, name: &str) -> Result<Option<Vec<u8>>, Trouble>;
    /// Whether there is an object of this name, its bytes not read.
    async fn has(&self, name: &str) -> Result<bool, Trouble>;
    /// Answers once there is no object of this name.
    async fn delete(&self, name: &str) -> Result<(), Trouble>;
}

/// The settings a place was set with, by the names its form gives them.
pub struct Settings(Vec<(String, String)>);

impl Settings {
    /// A set value, less the spaces a paste brings along.
    pub fn get(&self, name: &str) -> &str {
        let named = self.0.iter().find(|(set, _)| set == name);
        named.map_or("", |(_, value)| value.trim())
    }
}

impl From<Vec<(String, String)>> for Settings {
    fn from(settings: Vec<(String, String)>) -> Settings {
        Settings(settings)
    }
}

/// A kind of place as its program's placement reaches it.
pub trait Kind: 'static {
    const PROGRAM: &'static str;
    type Bodies: Bodies;
    /// The place these settings name, nothing asked of it yet, or why they name none.
    fn reach(ctx: Rc<Ctx>, settings: &Settings) -> Result<Self::Bodies, String>;
}

/// The placed code of a kind.
pub struct Keeper<K>(PhantomData<K>);

impl<K: Kind> Program for Keeper<K> {
    const NAME: &'static str = K::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl<K: Kind> Placed for Keeper<K> {
    const HEADS: Heads = Heads::None;
}

impl<K: Kind> Awaiting for Keeper<K> {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        handled::<K>(ctx, event).await
    }
}

/// The network and the machine as a placement has them.
#[allow(async_fn_in_trait)]
pub(crate) trait Seat {
    type Bodies: Bodies;
    /// The network, as the first part of every name it gives an object.
    fn network(&self) -> String;
    fn node(&self) -> &[u8];
    fn digest(&self, bytes: Vec<u8>) -> [u8; 32];
    async fn random(&self) -> Result<Label, Error>;
    async fn reach(&self, kept: &Kept) -> Result<Self::Bodies, String>;
    async fn place(&self) -> Result<Option<Kept>, Error>;
    async fn network_answers(&self, computer: &[u8]) -> Result<bool, Error>;
    /// How the network last heard of the storage of this label, where it lists it on this node.
    async fn heard_of(&self, label: &Label) -> Result<Option<Option<Standing>>, Error>;
    /// What the network keeps of each custody's blob at the block `seen` or a later one.
    async fn stowed(&self, seen: u64, blobs: &[Custody]) -> Result<Vec<Option<Stowed>>, Error>;
    /// Answers once no other run takes or deletes a body or tries the place, until this one ends.
    async fn alone(&self) -> Result<(), Error>;
    /// Whether this run is the one that speaks of the place to the network, until it ends.
    async fn speaks(&self) -> Result<bool, Error>;
    async fn bodies(&self, ids: Vec<abi::BlobId>) -> Result<Vec<Option<abi::Blob>>, Error>;
    async fn land(&self, op: &Op) -> Result<(), Error>;
}

fn follows(ctx: &Ctx, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: PLACE,
        program: ctx.env().program.clone(),
        prefixes: vec![PLACES.key(&node.to_vec())],
    }
}

/// Whether a run of `event` may have the place to try: none where it has not, else whether the
/// placement just loaded, so a place it tried before is tried again.
fn tries(event: &Event) -> Option<bool> {
    match event {
        Event::Seeded {
            id: PLACE, after, ..
        } => Some(*after == Seeding::Load),
        Event::Unanswered {
            id: PLACE, since, ..
        } => Some(*since == 0),
        Event::Changed { id: PLACE, .. } => Some(false),
        _ => None,
    }
}

async fn handled<K: Kind>(ctx: Ctx, event: Event) -> Result<(), Error> {
    if let Some(loaded) = tries(&event) {
        let seat = Hosted::<K>::new(ctx).await?;
        return match seat.next(loaded).await? {
            true => tried(&seat, loaded).await,
            false => Ok(()),
        };
    }
    match event {
        Event::Placed { .. } | Event::Unfinished { .. } => {
            let seat = Hosted::<K>::new(ctx).await?;
            let ask = follows(seat.ctx(), seat.node());
            halo_queue::placed_follow(seat.ctx(), &ask).await
        }
        Event::Lane {
            arrived: Arrived::Opened { stream, from, .. },
            ..
        } => hosted::served(&Hosted::<K>::new(ctx).await?, &from, stream).await,
        _ => Ok(()),
    }
}
