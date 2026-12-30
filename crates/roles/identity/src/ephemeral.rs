//! Ephemeral keys, on no account: what one lets whoever holds its secret at, and what that secret signs
//! as the key is added.
use abi::{AccountNumber, ProgramId, Scheme};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, unauthorized};

pub const EPHEMERAL_NAMESPACE: &[u8] = b"ducktape:identity:ephemeral";

abi::words! {
    /// What whoever holds an ephemeral key may do with the thing it is for. The program that keeps the
    /// thing takes a key for it or refuses it, so identity carries one that only that program has a
    /// name for.
    pub enum Rights {
        Read = 0,
    }
}

/// A resource as the program that keeps it names it; it has one account at most, for good.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ResourceAddress {
    pub program: ProgramId,
    pub kind: String,
    pub id: String,
}

/// What a key is to open: the thing, what may be done with it, until when, and what the key's secret
/// signed over it ([`EphemeralUse`]).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opening {
    pub place: ResourceAddress,
    pub rights: Rights,
    pub until: u64,
    pub proof: Vec<u8>,
}

/// A key on no account that lets whoever holds its secret at one thing until a day: its public key,
/// the thing, what they may do with it, until when, who opened it, none for the validators' vote, and
/// when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EphemeralKey {
    pub key: Vec<u8>,
    pub place: ResourceAddress,
    pub rights: Rights,
    pub until: u64,
    pub by: Option<AccountNumber>,
    pub at: u64,
}

/// What anyone is told of an ephemeral key: the program that answers what it signs, and until when.
/// Which of that program's things it is for stays unsaid, since an id may name a folder.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opens {
    pub program: ProgramId,
    pub rights: Rights,
    pub until: u64,
}

/// An ephemeral key among those of a thing, and whether it opens the thing now: one that ended does
/// not, nor one whose opener is stopped, nor an account's while the network answers its own alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ListedKey {
    pub key: EphemeralKey,
    pub opens: bool,
}

/// What an ephemeral key's secret signs, under [`EPHEMERAL_NAMESPACE`], as it is added: `by` is the
/// account that sends the op, none for the validators' vote. A key added on anybody's word would keep
/// whoever has its secret from an account of their own, and a proof that named no sender, which
/// everybody reads once it is sent, would let another account open a link again that was closed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EphemeralUse {
    pub network: Vec<u8>,
    pub place: ResourceAddress,
    pub rights: Rights,
    pub until: u64,
    pub by: Option<AccountNumber>,
}

impl EphemeralUse {
    pub fn preimage(&self) -> Vec<u8> {
        abi::encode(self)
    }

    /// The very bytes the secret signs: the namespace, its length before it, then the preimage, as
    /// every signature here is framed.
    pub fn signed(&self) -> Vec<u8> {
        let length = [EPHEMERAL_NAMESPACE.len() as u8];
        [&length, EPHEMERAL_NAMESPACE, &self.preimage()].concat()
    }
}

pub fn ephemeral_proven(
    ctx: &ExecCtx,
    key: &[u8],
    place: &ResourceAddress,
    rights: Rights,
    until: u64,
    by: Option<AccountNumber>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let bound = EphemeralUse {
        network: ctx.env().chain_id.clone(),
        place: place.clone(),
        rights,
        until,
        by,
    };
    let preimage = bound.preimage();
    let proven = ctx.verify(Scheme::Ed25519, key, EPHEMERAL_NAMESPACE, preimage, proof)?;
    match proven {
        true => Ok(()),
        false => Err(unauthorized(
            "the proof does not verify: sign this network, place, rights, until and by, the account that sends this or none for the validators' vote, with the secret of this key",
        )),
    }
}

#[test]
fn an_ephemeral_keys_secret_signs_the_network_the_thing_the_rights_the_end_and_who_sends_it() {
    let bound = EphemeralUse {
        network: b"home".to_vec(),
        place: ResourceAddress {
            program: "o/pages".into(),
            kind: "page".into(),
            id: "7".into(),
        },
        rights: Rights::Read,
        until: 2,
        by: Some(3),
    };
    let text = |text: &[u8]| [&(text.len() as u32).to_le_bytes(), text].concat();
    let place = [text(b"o/pages"), text(b"page"), text(b"7")].concat();
    let ends = [&[0][..], &2u64.to_le_bytes(), &[1], &3u64.to_le_bytes()].concat();
    let signed = [text(b"home"), place, ends].concat();
    assert_eq!(bound.preimage(), signed);
    assert_eq!(EPHEMERAL_NAMESPACE, b"ducktape:identity:ephemeral");
    let framed = [&[27][..], EPHEMERAL_NAMESPACE, &signed].concat();
    assert_eq!(bound.signed(), framed);
}
