//! One call per request, each reading back the one answer it takes and naming any other. What the
//! founder sends together is one Batch: one frame, landed in one block whole or not at all.

use abi::bulk::{self, Bulk, Fill};
use abi::founding::{Answer, Blob, Consent, Genesis, Input, Key, Reply, Request};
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

#[derive(Default)]
pub struct Batch {
    steps: Vec<bulk::Step>,
}

impl Batch {
    pub fn add<O: BorshSerialize>(&mut self, program: &str, op: &O) -> usize {
        self.steps.push(bulk::Step {
            target: program.to_owned(),
            payload: abi::encode(op),
            fills: Vec::new(),
        });
        self.steps.len() - 1
    }

    pub fn add_naming<O: BorshSerialize>(
        &mut self,
        step: usize,
        program: &str,
        op: impl Fn(u64) -> O,
    ) -> usize {
        let (low, high) = (abi::encode(&op(0)), abi::encode(&op(u64::MAX)));
        let slot = low.iter().zip(&high).take_while(|(low, high)| low == high);
        let fill = Fill {
            step: step as u32,
            len: u64::BITS / u8::BITS,
            at: slot.count() as u32,
        };
        let added = self.add(program, &op(0));
        self.steps[added].fills.push(fill);
        added
    }

    pub fn extend(&mut self, steps: Vec<bulk::Step>) {
        let before = self.steps.len() as u32;
        self.steps.extend(steps.into_iter().map(|mut step| {
            step.fills.iter_mut().for_each(|fill| fill.step += before);
            step
        }));
    }

    pub async fn send(self, port: &impl Port) -> Result<Vec<Vec<u8>>, Refused> {
        if self.steps.is_empty() {
            return Ok(Vec::new());
        }
        let bulk = Bulk { steps: self.steps };
        made(port, bulk::PROGRAM, &bulk).await
    }
}

pub async fn made<O: BorshSerialize, R: BorshDeserialize>(
    port: &impl Port,
    program: &str,
    op: &O,
) -> Result<R, Refused> {
    let output = send(port, program, op).await?;
    abi::decode(&output).map_err(|refusal| refusal.sentence)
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

pub async fn genesis(
    port: &impl Port,
    picked: Vec<String>,
    params: Vec<(String, Vec<u8>)>,
) -> Result<Genesis, Refused> {
    match port.call(Request::Create { picked, params }).await {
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

pub async fn packed(port: &impl Port, path: &str) -> Result<bool, Refused> {
    let request = Request::Read {
        path: path.to_owned(),
        offset: 0,
        len: 0,
    };
    match port.call(request).await {
        Answer::Read(read) => read.map(|held| held.is_some()),
        other => Err(unexpected("whether the pack holds a file", &other)),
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

pub async fn answered(port: &impl Port, input: Input) -> Result<Reply, Refused> {
    match port.call(Request::Ask(input)).await {
        Answer::Answered(reply) => Ok(reply),
        other => Err(unexpected("a question", &other)),
    }
}

pub async fn random(port: &impl Port, len: usize) -> Result<Vec<u8>, Refused> {
    let len = u32::try_from(len).map_err(|_| format!("{len} random bytes are too many"))?;
    match port.call(Request::Random { len }).await {
        Answer::Random(drawn) => Ok(drawn),
        other => Err(unexpected("a random draw", &other)),
    }
}

pub async fn laned(
    port: &impl Port,
    node: &[u8],
    lane: String,
    body: Vec<u8>,
) -> Result<Vec<u8>, Refused> {
    let request = Request::Lane {
        node: node.to_vec(),
        lane,
        body,
    };
    match port.call(request).await {
        Answer::Laned(answered) => answered,
        other => Err(unexpected("a lane call", &other)),
    }
}
