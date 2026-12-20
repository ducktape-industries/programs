//! What a program checks of an MLS (RFC 9420) message without the group's tree: a member's commit
//! or a new member's external commit, a KeyPackage's leaf, a GroupInfo's and a PrivateMessage's group
//! and epoch. It decodes the TLS framing by hand and verifies no signature: the members do.
mod wire;

use std::fmt;

use wire::Reader;

pub const MLS10: u16 = 1;
pub const X25519_SUITE: u16 = 1;

const PUBLIC_MESSAGE: u16 = 1;
const PRIVATE_MESSAGE: u16 = 2;
const GROUP_INFO: u16 = 4;
const MEMBER: u8 = 1;
const NEW_MEMBER_COMMIT: u8 = 4;
const APPLICATION: u8 = 1;
const COMMIT: u8 = 3;
const BY_VALUE: u8 = 1;
const BY_REFERENCE: u8 = 2;
const ADD: u16 = 1;
const REMOVE: u16 = 3;
const EXTERNAL_INIT: u16 = 6;
const BASIC: u16 = 1;
const FROM_KEY_PACKAGE: u8 = 1;
const FROM_UPDATE: u8 = 2;
const FROM_COMMIT: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Truncated,
    Trailing,
    LongerLengthThanNeeded,
    Version(u16),
    WireFormat(u16),
    Sender(u8),
    ContentType(u8),
    ProposalByReference,
    ProposalOrRef(u8),
    ProposalType(u16),
    CredentialType(u16),
    LeafSource(u8),
    Presence(u8),
    LeafOutsideTree(u32),
    RemovedTwice(u32),
    BlankLeafRemoved(u32),
    ExternalInitMissing,
    PathMissing,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Truncated => write!(f, "the message ends inside a field"),
            Refusal::Trailing => write!(f, "bytes follow the message"),
            Refusal::LongerLengthThanNeeded => {
                write!(f, "a vector length is not in its shortest encoding")
            }
            Refusal::Version(version) => write!(f, "protocol version {version} is not MLS 1.0"),
            Refusal::WireFormat(format) => write!(f, "wire format {format} is not the one asked"),
            Refusal::Sender(sender) => write!(f, "sender type {sender} is not the one asked"),
            Refusal::ContentType(content) => {
                write!(f, "content type {content} is not the one asked")
            }
            Refusal::ProposalByReference => {
                write!(
                    f,
                    "a commit names a proposal by reference; every proposal goes in by value"
                )
            }
            Refusal::ProposalOrRef(tag) => write!(f, "ProposalOrRef type {tag} is unknown"),
            Refusal::ProposalType(kind) => {
                write!(
                    f,
                    "proposal type {kind} is none a commit here carries (add, remove)"
                )
            }
            Refusal::CredentialType(kind) => write!(f, "credential type {kind} is not basic"),
            Refusal::LeafSource(source) => write!(f, "leaf node source {source} is unknown"),
            Refusal::Presence(tag) => write!(f, "an optional field's presence byte is {tag}"),
            Refusal::LeafOutsideTree(leaf) => write!(f, "leaf {leaf} is outside the tree"),
            Refusal::RemovedTwice(leaf) => write!(f, "leaf {leaf} is removed twice"),
            Refusal::BlankLeafRemoved(leaf) => write!(f, "leaf {leaf} holds no member"),
            Refusal::ExternalInitMissing => {
                write!(f, "an external commit carries no ExternalInit proposal")
            }
            Refusal::PathMissing => write!(f, "an external commit carries no path"),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaf {
    pub signature_key: Vec<u8>,
    pub identity: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPackage {
    pub cipher_suite: u16,
    pub leaf: Leaf,
    pub not_before: u64,
    pub not_after: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Added {
    pub key_package_bytes: Vec<u8>,
    pub key_package: KeyPackage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub committer: u32,
    pub adds: Vec<Added>,
    pub removes: Vec<u32>,
    pub path_leaf: Option<Leaf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entered {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub removes: Vec<u32>,
    pub leaf: Leaf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupInfo {
    pub group_id: Vec<u8>,
    pub epoch: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Application {
    pub group_id: Vec<u8>,
    pub epoch: u64,
}

pub fn commit(bytes: &[u8]) -> Result<Commit, Refusal> {
    let mut reader = Reader::new(bytes);
    message_header(&mut reader, PUBLIC_MESSAGE)?;
    let group_id = reader.vector()?.to_vec();
    let epoch = reader.u64()?;
    let sender = reader.u8()?;
    if sender != MEMBER {
        return Err(Refusal::Sender(sender));
    }
    let committer = reader.u32()?;
    reader.vector()?;
    let content = reader.u8()?;
    if content != COMMIT {
        return Err(Refusal::ContentType(content));
    }
    let mut adds = Vec::new();
    let mut removes = Vec::new();
    let mut proposals = Reader::new(reader.vector()?);
    while !proposals.is_empty() {
        proposal(&mut proposals, &mut adds, &mut removes)?;
    }
    let path_leaf = match reader.optional()? {
        true => {
            let leaf = leaf_node(&mut reader)?.0;
            reader.vector()?;
            Some(leaf)
        }
        false => None,
    };
    reader.vector()?;
    reader.vector()?;
    reader.vector()?;
    reader.end()?;
    Ok(Commit {
        group_id,
        epoch,
        committer,
        adds,
        removes,
        path_leaf,
    })
}

pub fn external_commit(bytes: &[u8]) -> Result<Entered, Refusal> {
    let mut reader = Reader::new(bytes);
    message_header(&mut reader, PUBLIC_MESSAGE)?;
    let group_id = reader.vector()?.to_vec();
    let epoch = reader.u64()?;
    let sender = reader.u8()?;
    if sender != NEW_MEMBER_COMMIT {
        return Err(Refusal::Sender(sender));
    }
    reader.vector()?;
    let content = reader.u8()?;
    if content != COMMIT {
        return Err(Refusal::ContentType(content));
    }
    let mut removes = Vec::new();
    let mut init = false;
    let mut proposals = Reader::new(reader.vector()?);
    while !proposals.is_empty() {
        external_proposal(&mut proposals, &mut removes, &mut init)?;
    }
    if !init {
        return Err(Refusal::ExternalInitMissing);
    }
    if !reader.optional()? {
        return Err(Refusal::PathMissing);
    }
    let leaf = leaf_node(&mut reader)?.0;
    reader.vector()?;
    reader.vector()?;
    reader.vector()?;
    reader.end()?;
    Ok(Entered {
        group_id,
        epoch,
        removes,
        leaf,
    })
}

pub fn group_info(bytes: &[u8]) -> Result<GroupInfo, Refusal> {
    let mut reader = Reader::new(bytes);
    message_header(&mut reader, GROUP_INFO)?;
    let version = reader.u16()?;
    if version != MLS10 {
        return Err(Refusal::Version(version));
    }
    reader.u16()?;
    let group_id = reader.vector()?.to_vec();
    let epoch = reader.u64()?;
    for _ in 0..5 {
        reader.vector()?;
    }
    reader.u32()?;
    reader.vector()?;
    reader.end()?;
    Ok(GroupInfo { group_id, epoch })
}

pub fn key_package(bytes: &[u8]) -> Result<KeyPackage, Refusal> {
    let mut reader = Reader::new(bytes);
    let read = key_package_body(&mut reader)?;
    reader.end()?;
    Ok(read)
}

pub fn application(bytes: &[u8]) -> Result<Application, Refusal> {
    let mut reader = Reader::new(bytes);
    message_header(&mut reader, PRIVATE_MESSAGE)?;
    let group_id = reader.vector()?.to_vec();
    let epoch = reader.u64()?;
    let content = reader.u8()?;
    if content != APPLICATION {
        return Err(Refusal::ContentType(content));
    }
    reader.vector()?;
    reader.vector()?;
    reader.vector()?;
    reader.end()?;
    Ok(Application { group_id, epoch })
}

pub fn place<T>(
    leaves: &mut Vec<Option<T>>,
    removes: &[u32],
    added: impl IntoIterator<Item = T>,
) -> Result<Vec<u32>, Refusal> {
    let mut seen = std::collections::BTreeSet::new();
    for leaf in removes {
        if !seen.insert(*leaf) {
            return Err(Refusal::RemovedTwice(*leaf));
        }
        let slot = leaves
            .get(*leaf as usize)
            .ok_or(Refusal::LeafOutsideTree(*leaf))?;
        if slot.is_none() {
            return Err(Refusal::BlankLeafRemoved(*leaf));
        }
    }
    for leaf in removes {
        leaves[*leaf as usize] = None;
    }
    let mut placed = Vec::new();
    for member in added {
        let blank = leaves.iter().position(Option::is_none);
        let index = match blank {
            Some(index) => {
                leaves[index] = Some(member);
                index
            }
            None => {
                leaves.push(Some(member));
                leaves.len() - 1
            }
        };
        placed.push(index as u32);
    }
    while matches!(leaves.last(), Some(None)) {
        leaves.pop();
    }
    Ok(placed)
}

fn message_header(reader: &mut Reader, wire_format: u16) -> Result<(), Refusal> {
    let version = reader.u16()?;
    if version != MLS10 {
        return Err(Refusal::Version(version));
    }
    let format = reader.u16()?;
    if format != wire_format {
        return Err(Refusal::WireFormat(format));
    }
    Ok(())
}

fn proposal(
    reader: &mut Reader,
    adds: &mut Vec<Added>,
    removes: &mut Vec<u32>,
) -> Result<(), Refusal> {
    match reader.u8()? {
        BY_VALUE => {}
        BY_REFERENCE => return Err(Refusal::ProposalByReference),
        other => return Err(Refusal::ProposalOrRef(other)),
    }
    match reader.u16()? {
        ADD => {
            let start = reader.position();
            let key_package = key_package_body(reader)?;
            let key_package_bytes = reader.since(start).to_vec();
            adds.push(Added {
                key_package_bytes,
                key_package,
            });
        }
        REMOVE => removes.push(reader.u32()?),
        other => return Err(Refusal::ProposalType(other)),
    }
    Ok(())
}

fn external_proposal(
    reader: &mut Reader,
    removes: &mut Vec<u32>,
    init: &mut bool,
) -> Result<(), Refusal> {
    match reader.u8()? {
        BY_VALUE => {}
        BY_REFERENCE => return Err(Refusal::ProposalByReference),
        other => return Err(Refusal::ProposalOrRef(other)),
    }
    match reader.u16()? {
        EXTERNAL_INIT => {
            reader.vector()?;
            *init = true;
        }
        REMOVE => removes.push(reader.u32()?),
        other => return Err(Refusal::ProposalType(other)),
    }
    Ok(())
}

fn key_package_body(reader: &mut Reader) -> Result<KeyPackage, Refusal> {
    let version = reader.u16()?;
    if version != MLS10 {
        return Err(Refusal::Version(version));
    }
    let cipher_suite = reader.u16()?;
    reader.vector()?;
    let (leaf, lifetime) = leaf_node(reader)?;
    reader.vector()?;
    reader.vector()?;
    let (not_before, not_after) = lifetime.ok_or(Refusal::LeafSource(FROM_UPDATE))?;
    Ok(KeyPackage {
        cipher_suite,
        leaf,
        not_before,
        not_after,
    })
}

type Lifetime = Option<(u64, u64)>;

fn leaf_node(reader: &mut Reader) -> Result<(Leaf, Lifetime), Refusal> {
    reader.vector()?;
    let signature_key = reader.vector()?.to_vec();
    let credential = reader.u16()?;
    if credential != BASIC {
        return Err(Refusal::CredentialType(credential));
    }
    let identity = reader.vector()?.to_vec();
    for _ in 0..5 {
        reader.vector()?;
    }
    let lifetime = match reader.u8()? {
        FROM_KEY_PACKAGE => Some((reader.u64()?, reader.u64()?)),
        FROM_UPDATE => None,
        FROM_COMMIT => {
            reader.vector()?;
            None
        }
        other => return Err(Refusal::LeafSource(other)),
    };
    reader.vector()?;
    reader.vector()?;
    let leaf = Leaf {
        signature_key,
        identity,
    };
    Ok((leaf, lifetime))
}

#[cfg(test)]
mod tests;
