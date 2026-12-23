//! Method bodies as a view built before [`BODIES_LEVEL`](crate::BODIES_LEVEL) writes and reads
//! them: borsh, in the shapes of that level (`methods.rs`, THE CODEC RULE). A host turns such a
//! view's requests and its own answers through here, and speaks the wire's codec everywhere else.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::{
    Addressed, Call, Change, HostMethods, HostWidget, Method as _, Pushed, RecipientCall, Submitted,
};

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
            "program.changes" => Self::of::<String, Option<Change>>(),
            HostWidget::KIND | HostMethods::KIND => Self::UNMOVED,
            _ => super::listed(kind).unwrap_or(Self::UNMOVED),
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

/// A request turned into the wire's codec, and the kind whose reply answers it: the request's own,
/// but for `recipient.call`, which is answered as the request it carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub body: Vec<u8>,
    pub answered_as: String,
}

pub fn request(kind: &str, body: &[u8]) -> Result<Asked, String> {
    if kind != RecipientCall::KIND {
        return Ok(Asked {
            body: (Bodies::named(kind).request)(body)?,
            answered_as: kind.to_owned(),
        });
    }
    let addressed: Addressed = super::decode(body)?;
    let carried = request(&addressed.kind, &addressed.payload)?;
    Ok(Asked {
        body: crate::encode(&Addressed {
            payload: carried.body,
            ..addressed
        }),
        answered_as: carried.answered_as,
    })
}

pub fn reply(kind: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    (Bodies::named(kind).reply)(body)
}

#[cfg(feature = "schema")]
pub fn asked(kind: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    if kind != RecipientCall::KIND {
        return (Bodies::named(kind).asked)(body);
    }
    let addressed: Addressed = crate::decode(body)?;
    Ok(super::encode(&Addressed {
        payload: asked(&addressed.kind, &addressed.payload)?,
        ..addressed
    }))
}
