//! What a client on a device brings to any program's sealed conversations, whichever they are: where
//! the device's member lies, and how its ops go out. A program's own `Client` is built over one.
use conversations_contract::Op;
use error::Error;
use mls_keys::Keys;
use mls_view::Device;

use crate::{Sent, Unlanded, Words};

pub trait Holder: 'static {
    type Host: Device;
    type Kept;
    type Keys<'a>: Keys
    where
        Self: 'a;

    fn words() -> Words;
    fn open(
        host: &Self::Host,
        chain: Vec<u8>,
        account: u64,
    ) -> impl Future<Output = Result<Self::Kept, Error>>;
    fn keys<'a>(host: &'a Self::Host, kept: &'a Self::Kept) -> Self::Keys<'a>;
    fn submit(host: &Self::Host, op: Op) -> impl Future<Output = Sent>;
    fn landed<T>(
        host: &Self::Host,
        ops: Vec<Op>,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> impl Future<Output = Result<Option<T>, Unlanded>>;
}
