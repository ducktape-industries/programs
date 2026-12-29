//! One call per request, each reading back the one answer it takes and naming any other. What the
//! founder sends together is one Batch: one frame, landed in one block whole or not at all.

use abi::bulk::{self, Bulk, Fill};
use abi::founding::{Answer, Blob, Consent, Genesis, Input, Key, Reply, Request};
use abi::{BlobId, Outcome, Refusal};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ask, Interface};

use super::PROGRAMS;
use crate::port::{Port, Refused};

fn unexpected(asked: &str, answer: &Answer) -> Refused {
    say!(
        node_answered_something_else,
        asked,
        answer = format!("{answer:?}")
    )
}

fn failed(why: String) -> Refused {
    say!(node_could_not, why)
}

pub fn refused(program: &str, refusal: Refusal) -> Refused {
    say!(program_refused, program, why = refusal.sentence)
}

pub fn unread(program: &str, refusal: Refusal) -> Refused {
    say!(answer_not_read, program, why = refusal.sentence)
}

async fn replied<Q: BorshSerialize, R: BorshDeserialize>(
    port: &impl Port,
    program: &str,
    query: &Q,
) -> Result<Result<R, Refusal>, Refused> {
    let request = Request::Query {
        program: program.to_owned(),
        query: abi::encode(query),
    };
    match port.call(request).await {
        Answer::Queried(Ok(bytes)) => {
            let reply = abi::decode(&bytes).map_err(|refusal| unread(program, refusal));
            reply.map(Ok)
        }
        Answer::Queried(Err(refusal)) => Ok(Err(refusal)),
        other => Err(unexpected(as_is!("Query"), &other)),
    }
}

pub async fn query<Q: BorshSerialize, R: BorshDeserialize>(
    port: &impl Port,
    program: &str,
    query: &Q,
) -> Result<R, Refused> {
    let reply = replied(port, program, query).await?;
    reply.map_err(|refusal| refused(program, refusal))
}

pub async fn asked<A: Ask>(port: &impl Port, program: &str, ask: A) -> Result<A::Reply, Refused> {
    let reply = posed(port, program, ask).await?;
    reply.map_err(|refusal| refused(program, refusal))
}

/// None where the program that runs is from before the question.
pub async fn known<A: Ask>(
    port: &impl Port,
    program: &str,
    ask: A,
) -> Result<Option<A::Reply>, Refused> {
    match posed(port, program, ask).await? {
        Ok(reply) => Ok(Some(reply)),
        Err(refusal) if refusal.reason == abi::reason::INVALID_INPUT => Ok(None),
        Err(refusal) => Err(refused(program, refusal)),
    }
}

async fn posed<A: Ask>(
    port: &impl Port,
    program: &str,
    ask: A,
) -> Result<Result<A::Reply, Refusal>, Refused> {
    let asked: <A::Program as Interface>::Query = ask.into();
    let reply = replied::<_, <A::Program as Interface>::Reply>(port, program, &asked).await?;
    let reply = match reply {
        Ok(reply) => reply,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let answer = A::answer(reply).ok_or_else(|| {
        say!(
            program_answered_another_question,
            program,
            asked = format!("{asked:?}")
        )
    });
    answer.map(Ok)
}

pub async fn awaited<A, T>(
    port: &impl Port,
    program: &str,
    ask: impl Fn() -> A,
) -> Result<T, Refused>
where
    A: Ask<Reply = Option<T>>,
{
    let head = programs_contract::ask::Program(program.to_owned());
    let (mut after, _) = asked(port, PROGRAMS, head).await?;
    loop {
        if let Some(held) = asked(port, program, ask()).await? {
            return Ok(held);
        }
        after = written(port, program, after).await?;
    }
}

pub async fn sent<O: BorshSerialize>(
    port: &impl Port,
    program: &str,
    op: &O,
) -> Result<Result<Vec<u8>, Refusal>, Refused> {
    let request = Request::Send {
        program: program.to_owned(),
        op: abi::encode(op),
    };
    match port.call(request).await {
        Answer::Sent(Outcome::Applied { output }) => Ok(Ok(output)),
        Answer::Sent(Outcome::Rejected(refusal)) => Ok(Err(refusal)),
        other => Err(unexpected(as_is!("Send"), &other)),
    }
}

pub async fn send<O: BorshSerialize>(
    port: &impl Port,
    program: &str,
    op: &O,
) -> Result<Vec<u8>, Refused> {
    let sent = sent(port, program, op).await?;
    sent.map_err(|refusal| refused(program, refusal))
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
    abi::decode(&output).map_err(|refusal| unread(program, refusal))
}

pub async fn founder_key(port: &impl Port, network: &str) -> Result<Key, Refused> {
    let request = Request::FounderKey {
        network: network.to_owned(),
    };
    match port.call(request).await {
        Answer::Keyed(key) => Ok(key),
        other => Err(unexpected(as_is!("FounderKey"), &other)),
    }
}

pub async fn genesis(
    port: &impl Port,
    picked: Vec<String>,
    params: Vec<(String, Vec<u8>)>,
) -> Result<Genesis, Refused> {
    match port.call(Request::Create { picked, params }).await {
        Answer::Genesis(made) => made.map_err(failed),
        other => Err(unexpected(as_is!("Create"), &other)),
    }
}

pub async fn put(port: &impl Port, kind: &str, blobs: Vec<Blob>) -> Result<Vec<BlobId>, Refused> {
    let request = Request::Put {
        kind: kind.to_owned(),
        blobs,
    };
    match port.call(request).await {
        Answer::Put(made) => made.map_err(failed),
        other => Err(unexpected(as_is!("Put"), &other)),
    }
}

pub async fn packed(port: &impl Port, path: &str) -> Result<bool, Refused> {
    let request = Request::Read {
        path: path.to_owned(),
        offset: 0,
        len: 0,
    };
    match port.call(request).await {
        Answer::Read(read) => read.map(|held| held.is_some()).map_err(failed),
        other => Err(unexpected(as_is!("Read"), &other)),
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
        Answer::Consented(consent) => consent.map_err(failed),
        other => Err(unexpected(as_is!("NodeConsent"), &other)),
    }
}

pub async fn written(port: &impl Port, program: &str, after: u64) -> Result<u64, Refused> {
    let request = Request::Written {
        program: program.to_owned(),
        after,
    };
    match port.call(request).await {
        Answer::Written(height) => Ok(height),
        other => Err(unexpected(as_is!("Written"), &other)),
    }
}

pub async fn answered(port: &impl Port, input: Input) -> Result<Reply, Refused> {
    match port.call(Request::Ask(input)).await {
        Answer::Answered(reply) => Ok(reply),
        other => Err(unexpected(as_is!("Ask"), &other)),
    }
}

pub async fn random(port: &impl Port, len: usize) -> Result<Vec<u8>, Refused> {
    let len = u32::try_from(len).map_err(|_| say!(too_many_random_bytes, len))?;
    match port.call(Request::Random { len }).await {
        Answer::Random(drawn) => Ok(drawn),
        other => Err(unexpected(as_is!("Random"), &other)),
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
        Answer::Laned(answered) => answered.map_err(failed),
        other => Err(unexpected(as_is!("Lane"), &other)),
    }
}
