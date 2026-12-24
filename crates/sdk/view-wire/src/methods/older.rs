//! Method bodies as a view built before [`BODIES_LEVEL`](crate::BODIES_LEVEL) writes and reads
//! them: borsh, in the shapes of that level (`methods.rs`, THE CODEC RULE). A host turns such a
//! view's requests and its own answers through here, and speaks the wire's codec everywhere else.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{
    BlobManifest, Call, Capability, Change, HostMethods, HostWidget, Manifested, Method as _,
    Pushed, Submitted, former,
};

const LAST_CAPABILITY: Capability = Capability::Text;

type Turned = Result<Vec<u8>, String>;

pub(super) struct Bodies {
    request: fn(&[u8]) -> Turned,
    reply: fn(&[u8]) -> Turned,
    #[cfg(feature = "schema")]
    asked: fn(&[u8]) -> Turned,
}

impl Bodies {
    pub(super) const fn of<Q, R>() -> Self
    where
        Q: BorshDeserialize + BorshSerialize + DeserializeOwned + Serialize,
        R: BorshSerialize + DeserializeOwned,
    {
        Self {
            request: from_borsh::<Q>,
            reply: to_borsh::<R>,
            #[cfg(feature = "schema")]
            asked: to_borsh::<Q>,
        }
    }

    const fn answered<Q>(reply: fn(&[u8]) -> Turned) -> Self
    where
        Q: BorshDeserialize + BorshSerialize + DeserializeOwned + Serialize,
    {
        Self {
            reply,
            ..Self::of::<Q, ()>()
        }
    }

    const UNMOVED: Self = Self {
        request: unmoved,
        reply: unmoved,
        #[cfg(feature = "schema")]
        asked: unmoved,
    };

    fn named(kind: &str) -> Self {
        match kind {
            "program.query" => Self::answered::<Call>(unmoved),
            "program.watch" => Self::answered::<Call>(pushed),
            "op.submit" => Self::of::<Call, Submitted>(),
            BlobManifest::KIND => Self::answered::<String>(manifested),
            "program.changes" => Self::of::<String, Option<Change>>(),
            HostWidget::KIND | HostMethods::KIND => Self::UNMOVED,
            _ => super::listed(kind)
                .or_else(|| former::listed(kind))
                .unwrap_or(Self::UNMOVED),
        }
    }
}

fn from_borsh<T: BorshDeserialize + Serialize>(bytes: &[u8]) -> Turned {
    super::decode::<T>(bytes).map(|value| crate::encode(&value))
}

fn to_borsh<T: DeserializeOwned + BorshSerialize>(bytes: &[u8]) -> Turned {
    crate::decode::<T>(bytes).map(|value| super::encode(&value))
}

fn unmoved(bytes: &[u8]) -> Turned {
    Ok(bytes.to_vec())
}

fn pushed(bytes: &[u8]) -> Turned {
    let Pushed(answer) = crate::decode(bytes)?;
    Ok(match answer {
        Some(answer) => [vec![1], answer].concat(),
        None => vec![0],
    })
}

fn manifested(bytes: &[u8]) -> Turned {
    let mut answer: Option<Manifested> = crate::decode(bytes)?;
    let view = answer.as_mut().and_then(|held| held.view.as_mut());
    if let Some(manifest) = view.and_then(|view| view.manifest.as_mut()) {
        let read = |named: &Capability| *named as u8 <= LAST_CAPABILITY as u8;
        manifest.capabilities.retain(read);
    }
    Ok(super::encode(&answer))
}

/// A request turned into the wire's codec.
pub fn request(kind: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    (Bodies::named(kind).request)(body)
}

pub fn reply(kind: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    (Bodies::named(kind).reply)(body)
}

#[cfg(feature = "schema")]
pub fn asked(kind: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    (Bodies::named(kind).asked)(body)
}
