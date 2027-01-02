//! What the network holds of one encrypted message and whose keys open its conversation, for a view that
//! shows both beside the words they open to.
use conversations_contract::{EncryptedWords, Kept, Resource, ask};
use encryption_role::PageRequest;
use error::Error;
use view::Host;

const OPENERS: u64 = 100;

/// A sealed conversation's message as the network holds it, none where it holds none, and the public
/// keys of who is in the conversation now, by account: one who joined since could not open that message,
/// and one who left could.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AsHeld {
    pub bytes: Option<Vec<u8>>,
    pub keys: Vec<(u64, Vec<u8>)>,
}

pub async fn held(host: Host, resource: Resource, seq: u64) -> Result<AsHeld, Error> {
    let said = ask::EncryptedWords {
        resource: resource.clone(),
        after: seq.saturating_sub(1),
        limit: 1,
    };
    let talk = host.query(said).await?;
    match talk.and_then(|talk| talk.read()) {
        Some(talk) => with_an_agent(&host, resource, talk, seq).await,
        None => in_a_group(&host, resource, seq).await,
    }
}

async fn in_a_group(host: &Host, resource: Resource, seq: u64) -> Result<AsHeld, Error> {
    let group = ask::Group {
        resource: resource.clone(),
    };
    let Some(group) = host.query(group).await? else {
        return Ok(AsHeld::default());
    };
    let posted = ask::MlsSealed {
        resource,
        after: seq.saturating_sub(1),
        limit: 1,
    };
    let mut posted = host.query(posted).await?.into_iter();
    let mut keys: Vec<_> = (group.leaves.into_iter().flatten())
        .map(|leaf| (leaf.account, leaf.mls_signature_key.to_vec()))
        .collect();
    keys.sort();
    Ok(AsHeld {
        bytes: posted.find(|row| row.seq == seq).map(|row| row.message),
        keys,
    })
}

/// A message to or from an agent has no group: it stands as parts under the key that `encryption` keeps
/// for its conversation, which the agent has no copy of.
async fn with_an_agent(
    host: &Host,
    resource: Resource,
    talk: EncryptedWords,
    seq: u64,
) -> Result<AsHeld, Error> {
    let openers = encryption_role::ask::Openers {
        thing: resource,
        page: PageRequest::first(OPENERS),
    };
    let openers = host.query(openers).await?;
    let openers = openers.into_iter().flat_map(|page| page.items);
    let accounts: Vec<u64> = openers.map(|opener| opener.account).collect();
    let keys = host.query(mls_role::ask::Keys {
        accounts: accounts.clone(),
    });
    let keys = accounts.into_iter().zip(keys.await?);
    let mut said = talk.said.into_iter();
    Ok(AsHeld {
        bytes: said
            .find(|said| said.seq == seq)
            .and_then(|said| encrypted(&said.words)),
        keys: keys
            .filter_map(|(account, key)| Some((account, key?.public)))
            .collect(),
    })
}

/// The encrypted bytes of a message's parts, one after the other. A notice repeats the words of its part.
fn encrypted(words: &Kept) -> Option<Vec<u8>> {
    let Kept::Sealed(words) = words else {
        return None;
    };
    let parts = sealed_words::parts(words).into_iter();
    let bytes: Vec<Vec<u8>> = parts.filter_map(|part| Some(part.sealed?.bytes)).collect();
    (!bytes.is_empty()).then(|| bytes.concat())
}
