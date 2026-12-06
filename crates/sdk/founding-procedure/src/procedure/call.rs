//! One call per request, each reading back the one answer it takes and naming any other.

use abi::founding::{Answer, Blob, Consent, Found, Genesis, Input, InputKind, Key, Reply, Request};
use abi::{BlobId, Outcome, Refusal};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ask, Interface};

use crate::port::{Port, Refused};

fn unexpected(asked: &str, answer: &Answer) -> Refused {
    format!("The node answered {asked} with something else: {answer:?}")
}

pub async fn query<Q: BorshSerialize, R: BorshDeserialize>(
    port: &impl Port,
    program: &str,
    query: &Q,
) -> Result<R, Refused> {
    let request = Request::Query {
        program: program.to_owned(),
        query: abi::encode(query),
    };
    match port.call(request).await {
        Answer::Queried(Ok(bytes)) => abi::decode(&bytes).map_err(|refusal| refusal.sentence),
        Answer::Queried(Err(refusal)) => Err(refusal.sentence),
        other => Err(unexpected("a query", &other)),
    }
}

pub async fn asked<A: Ask>(port: &impl Port, program: &str, ask: A) -> Result<A::Reply, Refused> {
    let asked: <A::Program as Interface>::Query = ask.into();
    let reply: <A::Program as Interface>::Reply = query(port, program, &asked).await?;
    A::answer(reply).ok_or_else(|| format!("{program} answered another question than {asked:?}"))
}

pub async fn sent<O: BorshSerialize>(
    port: &impl Port,
    program: &str,
    op: &O,
) -> Result<Vec<u8>, Refusal> {
    let request = Request::Send {
        program: program.to_owned(),
        op: abi::encode(op),
    };
    match port.call(request).await {
        Answer::Sent(Outcome::Applied { output }) => Ok(output),
        Answer::Sent(Outcome::Rejected(refusal)) => Err(refusal),
        other => Err(Refusal::new(
            abi::reason::UNEXPECTED_REPLY,
            unexpected("an op", &other),
        )),
    }
}

pub async fn send<O: BorshSerialize>(
    port: &impl Port,
    program: &str,
    op: &O,
) -> Result<Vec<u8>, Refused> {
    sent(port, program, op)
        .await
        .map_err(|refusal| refusal.sentence)
}

pub async fn made<O: BorshSerialize, R: BorshDeserialize>(
    port: &impl Port,
    program: &str,
    op: &O,
) -> Result<R, Refused> {
    let output = send(port, program, op).await?;
    abi::decode(&output).map_err(|refusal| refusal.sentence)
}

pub async fn ask(
    port: &impl Port,
    title: &str,
    caption: &str,
    kind: InputKind,
) -> Result<Reply, Refused> {
    let input = Input {
        title: title.to_owned(),
        caption: caption.to_owned(),
        kind,
    };
    match port.call(Request::Ask(input)).await {
        Answer::Answered(reply) => Ok(reply),
        other => Err(unexpected("a question", &other)),
    }
}

pub async fn founder_key(port: &impl Port, network: &str) -> Result<Key, Refused> {
    let request = Request::FounderKey {
        network: network.to_owned(),
    };
    match port.call(request).await {
        Answer::Keyed(key) => Ok(key),
        other => Err(unexpected("the founder's key", &other)),
    }
}

pub async fn genesis(port: &impl Port, found: Found) -> Result<Genesis, Refused> {
    match port.call(Request::Found(found)).await {
        Answer::Genesis(made) => made,
        other => Err(unexpected("the founding", &other)),
    }
}

pub async fn put(port: &impl Port, kind: &str, blobs: Vec<Blob>) -> Result<Vec<BlobId>, Refused> {
    let request = Request::Put {
        kind: kind.to_owned(),
        blobs,
    };
    match port.call(request).await {
        Answer::Put(made) => made,
        other => Err(unexpected("the blobs to put", &other)),
    }
}

pub async fn node_consent(
    port: &impl Port,
    account: u64,
    generation: u64,
    expires_at: u64,
) -> Result<Consent, Refused> {
    let request = Request::NodeConsent {
        account,
        generation,
        expires_at,
    };
    match port.call(request).await {
        Answer::Consented(consent) => consent,
        other => Err(unexpected("the node's consent", &other)),
    }
}

pub async fn written(port: &impl Port, program: &str, after: u64) -> Result<u64, Refused> {
    let request = Request::Written {
        program: program.to_owned(),
        after,
    };
    match port.call(request).await {
        Answer::Written(height) => Ok(height),
        other => Err(unexpected("a wait on a program's writes", &other)),
    }
}

pub async fn read(port: &impl Port, path: &str) -> Result<Option<Vec<u8>>, Refused> {
    let mut bytes = Vec::new();
    loop {
        let request = Request::Read {
            path: path.to_owned(),
            offset: bytes.len() as u64,
            len: files::CHUNK_SIZE,
        };
        let page = match port.call(request).await {
            Answer::Read(Ok(Some(page))) => page,
            Answer::Read(Ok(None)) => return Ok(None),
            Answer::Read(Err(why)) => return Err(why),
            other => return Err(unexpected("a read", &other)),
        };
        let last = (page.len() as u64) < files::CHUNK_SIZE;
        bytes.extend(page);
        if last {
            return Ok(Some(bytes));
        }
    }
}
