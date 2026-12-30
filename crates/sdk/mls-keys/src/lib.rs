//! A device's MLS member behind one interface, `Keys`, whoever holds it: kept by its holder (`Kept`)
//! or asked of a host over the wire (`Asked`), each operation one `Call` that `answer` serves.
pub mod computers;
#[cfg(feature = "view")]
mod in_view;
mod kept;
pub mod recovery;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSerialize};
use error::Error;

#[cfg(feature = "view")]
pub use in_view::{Hosted, HostedTurn};
pub use kept::{Kept, KeptAt, Names, Store, Turn, keep_sealed, kept_sealed};
pub use mls_member;

/// The name a network's seals and groups are bound to: its label, which a chain id keeps across
/// its foundings.
pub fn network(chain_id: &str) -> String {
    chain_id
        .parse::<ducklink::ChainId>()
        .map_or_else(|_| chain_id.to_owned(), |chain| chain.label)
}

/// What one secret the account's devices share is sealed for, under the archive key of `epoch`.
pub fn share_label(devices: &str, epoch: u64, name: &[u8; 32]) -> String {
    format!("shared secret {devices} {epoch} {}", abi::hex(name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Agreement {
    pub secret: [u8; 32],
    pub public: [u8; 32],
}

impl Agreement {
    pub fn of(secret: [u8; 32]) -> Self {
        Agreement {
            secret,
            public: seal::device_public(&secret),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Heard {
    Said { plain: Vec<u8>, sender: Vec<u8> },
    Moved,
    Removed,
    Unheard,
}

impl From<mls_member::Heard> for Heard {
    fn from(heard: mls_member::Heard) -> Self {
        match heard {
            mls_member::Heard::Said(plain, sender) => Heard::Said { plain, sender },
            mls_member::Heard::Moved => Heard::Moved,
            mls_member::Heard::Removed => Heard::Removed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Unconfirmed {
    pub message: Vec<u8>,
    pub epoch: u64,
    pub generation: u32,
    pub generation_id: Option<Vec<u8>>,
}

impl From<mls_member::Unconfirmed> for Unconfirmed {
    fn from(said: mls_member::Unconfirmed) -> Self {
        Unconfirmed {
            message: said.message,
            epoch: said.epoch,
            generation: said.generation,
            generation_id: said.generation_id,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Binding {
    Unbound,
    Held,
    Missing { emulation: Vec<u8> },
}

impl From<mls_member::Binding> for Binding {
    fn from(binding: mls_member::Binding) -> Self {
        match binding {
            mls_member::Binding::Unbound => Binding::Unbound,
            mls_member::Binding::Held => Binding::Held,
            mls_member::Binding::Missing(emulation) => Binding::Missing { emulation },
        }
    }
}

/// A batch of an account's KeyPackages: one to use once each, and one that joins any number of groups
/// with the keys every device of the account opens it by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Offered {
    pub one_time: Vec<Vec<u8>>,
    pub last_resort: Vec<u8>,
    pub last_resort_keys: Vec<u8>,
    pub upload: Vec<u8>,
}

impl From<mls_member::AccountPackages> for Offered {
    fn from(made: mls_member::AccountPackages) -> Self {
        Offered {
            one_time: made.one_time,
            last_resort: made.last_resort,
            last_resort_keys: made.last_resort_keys,
            upload: made.upload,
        }
    }
}

pub type Committed = (Vec<u8>, Option<Vec<u8>>);

pub fn group_id(chain: &[u8], place: &str) -> Vec<u8> {
    abi::encode(&(chain.to_vec(), place.to_owned()))
}

/// The name the keys a program lends stand under, beside the readers of its groups.
pub fn keys_of(program: &str) -> Vec<u8> {
    format!("keys/{program}").into_bytes()
}

#[allow(async_fn_in_trait)]
pub trait Ending {
    async fn end(self) -> Result<(), Error>;
}

#[allow(async_fn_in_trait)]
pub trait Transport {
    type Turn: Ending;

    async fn ask(&self, call: Vec<u8>) -> Result<Vec<u8>, Error>;
    async fn turn(&self) -> Result<Self::Turn, Error>;
}

pub struct Asked<T>(pub T);

fn encode<T: BorshSerialize>(value: &T) -> Result<Vec<u8>, Error> {
    borsh::to_vec(value).map_err(|error| Error::new("wrong_state", format!("sealing: {error}")))
}

fn decode<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    let what = "the keeper answered in another shape";
    T::try_from_slice(bytes).map_err(|_| Error::new("wrong_state", format!("sealing: {what}")))
}

macro_rules! changes {
    (change) => {
        true
    };
    (read) => {
        false
    };
}

pub const UNKNOWN: &str = "unknown_request";

fn unknown() -> Error {
    Error::new(UNKNOWN, "a call this keeper does not know")
}

pub fn is_unknown(refusal: &Error) -> bool {
    refusal.code == UNKNOWN
}

pub const LATER_FORM: &str = "later_form";

pub fn is_of_a_later_form(refusal: &Error) -> bool {
    refusal.code == LATER_FORM
}

macro_rules! calls {
    (
        $($variant:ident => $kind:ident fn $name:ident($($arg:ident: $ty:ty),*) -> $answer:ty;)*
        [retired: $($retired:ident),*]
        $($late:ident => $late_kind:ident fn $late_name:ident($($late_arg:ident: $late_ty:ty),*) -> $late_answer:ty;)*
    ) => {
        #[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
        pub enum Call {
            $($variant { $($arg: $ty),* },)*
            $($retired,)*
            $($late { $($late_arg: $late_ty),* },)*
        }

        served! {
            $($variant => $kind fn $name($($arg: $ty),*) -> $answer;)*
            $($late => $late_kind fn $late_name($($late_arg: $late_ty),*) -> $late_answer;)*
            [retired: $($retired),*]
        }
    };
}

macro_rules! served {
    (
        $($variant:ident => $kind:ident fn $name:ident($($arg:ident: $ty:ty),*) -> $answer:ty;)*
        [retired: $($retired:ident),*]
    ) => {
        impl Call {
            pub fn changes(&self) -> bool {
                match self {
                    $(Call::$variant { .. } => changes!($kind),)*
                    $(Call::$retired => false,)*
                }
            }
        }

        #[allow(async_fn_in_trait)]
        pub trait Keys {
            type Turn<'a>: Ending
            where
                Self: 'a;

            async fn turn(&self) -> Result<Self::Turn<'_>, Error>;
            $(async fn $name(&self, $($arg: $ty),*) -> Result<$answer, Error>;)*
        }

        pub fn read(call: &[u8]) -> Result<Call, Error> {
            match Call::try_from_slice(call).map_err(|_| unknown())? {
                $(Call::$retired => Err(unknown()),)*
                call => Ok(call),
            }
        }

        pub async fn answer<K: Keys>(keys: &K, call: Call) -> Result<Vec<u8>, Error> {
            match call {
                $(Call::$variant { $($arg),* } => encode(&keys.$name($($arg),*).await?),)*
                $(Call::$retired => Err(unknown()),)*
            }
        }

        impl<T: Transport> Keys for Asked<T> {
            type Turn<'a> = T::Turn where Self: 'a;

            async fn turn(&self) -> Result<Self::Turn<'_>, Error> {
                self.0.turn().await
            }

            $(async fn $name(&self, $($arg: $ty),*) -> Result<$answer, Error> {
                let answered = self.0.ask(encode(&Call::$variant { $($arg),* })?).await?;
                decode(&answered)
            })*
        }
    };
}

calls! {
    SignatureKey => read fn signature_key() -> [u8; 32];
    Agreement => read fn agreement() -> [u8; 32];
    Unwrap => read fn unwrap(wrapped: Vec<u8>, channel: String, epoch: u64) -> Option<[u8; 32]>;
    Seal => read fn seal(label: String, plain: Vec<u8>) -> Vec<u8>;
    Open => read fn open(label: String, sealed: Vec<u8>) -> Option<Vec<u8>>;
    KeyPackages => change fn key_packages(count: u32) -> (Vec<Vec<u8>>, Vec<u8>);
    LastResort => read fn last_resort(key_package: Vec<u8>) -> Option<bool>;
    HoldsKey => read fn holds_key(key: [u8; 32]) -> bool;
    Epoch => read fn epoch(place: String) -> Option<u64>;
    Leaf => read fn leaf(place: String) -> Option<u32>;
    Forget => change fn forget(place: String) -> ();
    Join => change fn join(place: String, welcome: Vec<u8>) -> ();
    Pending => read fn pending(place: String) -> Option<Vec<u8>>;
    Settle => change fn settle(place: String, landed: bool) -> ();
    Hear => change fn hear(place: String, sent: Vec<u8>) -> Heard;
    Found => change fn found(place: String) -> ();
    Snapshot => read fn snapshot(place: String) -> Vec<u8>;
    Export => read fn export(place: String, label: String, len: u32) -> Vec<u8>;
    ExportPending => read fn export_pending(place: String, label: String, len: u32) -> Vec<u8>;
    Advertises => read fn advertises(place: String) -> bool;
    Advertise => change fn advertise(place: String) -> Committed;
    Propose => change fn propose(place: String, adds: Vec<Vec<u8>>, removes: Vec<u32>) -> Committed;
    ProposeEmulated => change fn propose_emulated(
        place: String,
        emulation: Vec<u8>,
        rotate: Option<[u8; 32]>,
        adds: Vec<Vec<u8>>,
        removes: Vec<u32>
    ) -> Committed;
    Emulate => change fn emulate(devices: String) -> Vec<u8>;
    AccountKey => read fn account_key() -> ([u8; 32], Vec<u8>);
    HoldAccountKey => change fn hold_account_key(held: Vec<u8>) -> [u8; 32];
    AccountKeyPackages => change fn account_key_packages(
        key: [u8; 32],
        emulation: Vec<u8>,
        count: u32
    ) -> (Vec<Vec<u8>>, Vec<u8>);
    Shared => read fn shared(place: String) -> bool;
    Bound => read fn bound(place: String) -> bool;
    AllVc => read fn all_vc(place: String) -> bool;
    Cursor => read fn cursor(place: String) -> u64;
    ReadTo => change fn read_to(place: String, seq: u64) -> ();
    Retain => change fn retain(devices: String, upload: Vec<u8>) -> ();
    Say => change fn say(place: String, plain: Vec<u8>) -> Vec<u8>;
    SayUnconfirmed => change fn say_unconfirmed(place: String, plain: Vec<u8>) -> Unconfirmed;
    Confirm => change fn confirm(place: String, epoch: u64, generation: u32) -> ();
    Adopt => change fn adopt(place: String, snapshot: Vec<u8>) -> ();
    Binding => read fn binding(place: String) -> Option<Binding>;
    Share => read fn share(emulation: Vec<u8>) -> Vec<u8>;
    Emulations => read fn emulations() -> Vec<Vec<u8>>;
    [retired: Enter, Door]
    Lend => read fn lend(place: String) -> ();
    NameGroup => change fn name_group(place: String, group_id: Vec<u8>) -> ();
    JoinAdded => change fn join_added(place: String, welcome: Vec<u8>, commit: Vec<u8>) -> ();
    AccountPackages => change fn account_packages(
        key: [u8; 32],
        emulation: Vec<u8>,
        count: u32
    ) -> Offered;
    HoldPackage => change fn hold_package(opened_by: Vec<u8>) -> ();
    LendKeys => read fn lend_keys(keys: Option<Vec<u8>>) -> ();
}
