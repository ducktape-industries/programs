//! What the code of a program does with its things on the device of whoever asks, and how it reaches the
//! keys: they stay with the code of the program at the role `encryption`, which answers a program about
//! that program's own things alone.
use std::fmt;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Ask, DAMAGED, KEY_BEHIND, NO_KEY, NOT_ALLOWED, Named, Resource, Sealed, Until};

const UNREAD: &str = "unread_answer";
const UNKNOWN: &str = "unknown_request";

/// Why something is not encrypted or decrypted here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No device has made the thing's key yet, or this one was not given it yet.
    NoKey,
    /// Somebody who could have the key opens the thing no more, and its next one has to come first.
    KeyBehind,
    /// The person may not open this, or said no.
    NotAllowed,
    /// The text is not under the key and the name it is said to be.
    Damaged,
    /// This app is from before one program's code could ask another's: the person has to update it.
    AppTooOld,
    /// Nobody looked at the thing: the network did not answer, say.
    Failed(error::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::NoKey => "this has no key on this device yet",
            Error::KeyBehind => "somebody was taken out, and the next key is not here yet",
            Error::NotAllowed => "this may not be opened",
            Error::Damaged => "this does not fit its key",
            Error::AppTooOld => "this app is too old to open what is encrypted: update it",
            Error::Failed(why) => &why.message,
        })
    }
}

impl From<error::Error> for Error {
    fn from(refused: error::Error) -> Self {
        match refused.code.as_str() {
            NO_KEY => Error::NoKey,
            KEY_BEHIND => Error::KeyBehind,
            NOT_ALLOWED => Error::NotAllowed,
            DAMAGED => Error::Damaged,
            UNKNOWN => Error::AppTooOld,
            _ => Error::Failed(refused),
        }
    }
}

impl From<Error> for error::Error {
    fn from(why: Error) -> Self {
        let code = match &why {
            Error::Failed(refused) => return refused.clone(),
            Error::NoKey => NO_KEY,
            Error::KeyBehind => KEY_BEHIND,
            Error::NotAllowed => NOT_ALLOWED,
            Error::Damaged => DAMAGED,
            Error::AppTooOld => UNKNOWN,
        };
        error::Error::new(code, why.to_string())
    }
}

pub(crate) fn answer<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    borsh::from_slice(bytes).map_err(|unread| {
        let why = format!("the answer does not read: {unread}");
        Error::Failed(error::Error::new(UNREAD, why))
    })
}

/// The half of the trait that a program's code on a device implements. `thing` names what is encrypted,
/// saved or not (`crate::Named`); whoever writes a text draws its name first.
pub trait Encryption {
    const PROGRAM: &'static str;
    #[cfg(feature = "view")]
    const PACK: Option<&'static view::sentence::Pack> = None;

    fn encrypt(
        &self,
        thing: Resource,
        plain: Vec<u8>,
    ) -> impl Future<Output = Result<Sealed, Error>>;

    fn decrypt(
        &self,
        thing: Resource,
        sealed: Sealed,
    ) -> impl Future<Output = Result<Vec<u8>, Error>>;

    /// What [`Keys::comes`] answers of the thing's own key.
    fn comes(&self, thing: Resource, version: u32) -> impl Future<Output = Result<bool, Error>>;

    /// Whether the program `who` has the thing's texts without the person being asked each time. Refused
    /// where that could not be read: the ask is, too, and no card asks the person instead.
    fn lets(&self, _who: &str, _thing: &Resource) -> impl Future<Output = Result<bool, Error>> {
        async { Ok(false) }
    }

    fn called(&self, _thing: &Resource) -> impl Future<Output = Option<String>> {
        async { None }
    }
}

/// What one program's code asks another's by this trait, sent beside `crate::TRAIT`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Call {
    /// Answered with a `Sealed`.
    Encrypt { thing: Resource, plain: Vec<u8> } = 0,
    /// Answered with the text.
    Decrypt { thing: Resource, sealed: Sealed } = 1,
    /// Answered as [`Ask::Comes`] is, and sent by `device.wait` too.
    Comes { thing: Resource, version: u32 } = 2,
}

/// Whoever brings an ask to the code of the program at the role `encryption`, and its answer back.
pub trait Asks {
    fn ask(&self, ask: Ask) -> impl Future<Output = Result<Vec<u8>, error::Error>>;
}

/// The keys of a program's own things, for its code on a device.
#[derive(Clone, Debug, Default)]
pub struct Keys<A>(pub A);

impl<A: Asks> Keys<A> {
    async fn answered<T: BorshDeserialize>(&self, ask: Ask) -> Result<T, Error> {
        answer(&self.0.ask(ask).await?)
    }

    pub async fn encrypt(&self, named: &Resource, plain: Vec<u8>) -> Result<Sealed, Error> {
        let Named { thing, item } = Named::of(named);
        self.answered(Ask::Encrypt {
            kind: thing.kind,
            id: thing.id,
            item,
            plain,
        })
        .await
    }

    pub async fn decrypt(&self, named: &Resource, sealed: Sealed) -> Result<Vec<u8>, Error> {
        let Named { thing, item } = Named::of(named);
        let ask = Ask::Decrypt {
            kind: thing.kind,
            id: thing.id,
            item,
            sealed,
        };
        Ok(self.0.ask(ask).await?)
    }

    async fn wait(&self, thing: &Resource, until: Until) -> Result<u32, Error> {
        let Resource { kind, id, .. } = thing.clone();
        self.answered(Ask::Wait { kind, id, until }).await
    }

    pub async fn wait_for_next(&self, thing: &Resource, after: Option<u32>) -> Result<u32, Error> {
        self.wait(thing, Until::Next { after }).await
    }

    pub async fn wait_to_open(&self, thing: &Resource, version: u32) -> Result<(), Error> {
        self.wait(thing, Until::Opens { version }).await?;
        Ok(())
    }

    /// Whether a text under this version opens on this device, once that is settled ([`Ask::Comes`]).
    pub async fn comes(&self, named: &Resource, version: u32) -> Result<bool, Error> {
        let Resource { kind, id, .. } = Named::of(named).thing;
        self.answered(Ask::Comes { kind, id, version }).await
    }

    pub async fn bring(&self, thing: &Resource, name: &str, key: [u8; 32]) -> Result<(), Error> {
        let Resource { kind, id, .. } = thing.clone();
        let name = name.to_owned();
        self.0
            .ask(Ask::Bring {
                kind,
                id,
                name,
                key,
            })
            .await?;
        Ok(())
    }

    pub async fn brought(&self, thing: &Resource, name: &str) -> Result<Vec<[u8; 32]>, Error> {
        let Resource { kind, id, .. } = thing.clone();
        let name = name.to_owned();
        self.answered(Ask::Brought { kind, id, name }).await
    }
}
