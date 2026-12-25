//! The light client one network runs of another: core's `light` over the hash and signature checks a
//! program asks its host for, held to what a link trusts; a row's bytes proven under the crosspond
//! root a header gave; and a network's genesis id.
use ::light::{Refused, Trust};
use ::program::{Error, QueryCtx, Scheme, code, invalid, stale};

use crate::state::{Accepted, LinkRow, Trusted};
use crate::{
    Beginning, Header, LinkId, NetworkId, Opened, PROGRAM, Relay, StateProof, halos_key, opened_key,
};

pub(crate) fn genesis(
    ctx: &QueryCtx,
    name: &str,
    time: u64,
    beginning: Option<&Beginning>,
) -> NetworkId {
    ::light::genesis(&Host(ctx), name.as_bytes(), time, beginning)
}

struct Host<'a>(&'a QueryCtx);

impl ::light::Checks for Host<'_> {
    fn sha256(&self, bytes: &[u8]) -> [u8; 32] {
        self.0.sha256(bytes.to_vec())
    }

    fn ed25519(&self, key: &[u8], namespace: &[u8], message: &[u8], signature: &[u8]) -> bool {
        self.0
            .verify(Scheme::Ed25519, key, namespace, message, signature)
            .unwrap_or_default()
    }
}

fn refused(refused: Refused) -> Error {
    let sentence = refused.to_string();
    match refused {
        Refused::Earlier { .. } => stale(format!("{sentence}: send a later one")),
        Refused::Unlinked { .. } => Error::new(code::NOT_YET, sentence),
        Refused::Forged(_) => invalid(sentence),
    }
}

pub(crate) struct Checked {
    pub(crate) trusted: Trusted,
    pub(crate) header: Accepted,
    pub(crate) time: u64,
}

pub(crate) fn check(ctx: &QueryCtx, link: &LinkRow, header: &Header) -> Result<Checked, Error> {
    if header.kind != link.kind {
        return Err(invalid(
            "the header is certified another way than the link's network is",
        ));
    }
    let held = Trust {
        network: link.name.clone(),
        epoch_length: link.epoch_length,
        epoch: link.trusted.epoch,
        validators: link.trusted.validators.clone(),
    };
    let (trust, accepted) = held.accept_by(&Host(ctx), header).map_err(refused)?;
    Ok(Checked {
        trusted: Trusted {
            epoch: trust.epoch,
            validators: trust.validators,
        },
        header: Accepted {
            height: accepted.height,
            root: accepted.root(PROGRAM).map_err(refused)?,
        },
        time: accepted.time,
    })
}

pub(crate) fn led(
    ctx: &QueryCtx,
    name: &str,
    beginning: &Beginning,
    header: &Header,
) -> Result<(), Error> {
    let began = Trust {
        network: name.to_owned(),
        epoch_length: beginning.epoch_length,
        epoch: 0,
        validators: seated(&beginning.validators)?,
    };
    began
        .accept_by(&Host(ctx), header)
        .map(drop)
        .map_err(refused)
}

pub(crate) fn held(
    root: &[u8; 32],
    key: &[u8],
    value: &[u8],
    proof: &StateProof,
    row: impl std::fmt::Display,
) -> Result<(), Error> {
    if state_proof::holds(root, proof.location, &proof.proof, key, value) {
        return Ok(());
    }
    Err(invalid(format!(
        "the proof does not hold {row} under the header's crosspond root"
    )))
}

pub(crate) fn opened(
    root: &[u8; 32],
    peer: LinkId,
    expected: &Opened,
    proof: &StateProof,
) -> Result<(), Error> {
    let row = format!(
        "that the other network's link {peer} opened to this one, pinning this network's own validators,"
    );
    held(root, &opened_key(peer), &abi::encode(expected), proof, row)
}

pub(crate) fn named_halos(
    root: &[u8; 32],
    halos: &[Relay],
    proof: &StateProof,
) -> Result<(), Error> {
    let row = "these halos in the other network's Halos row";
    held(
        root,
        &halos_key(),
        &abi::encode(&halos.to_vec()),
        proof,
        row,
    )
}

pub(crate) fn proven_height(header: &Header) -> Result<u64, Error> {
    ::light::settled_height(header).map_err(refused)
}

pub(crate) fn seated(validators: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Error> {
    ::light::seated(validators).map_err(refused)
}
