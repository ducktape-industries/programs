//! The network as one key of an account reaches it: what it asks, what it sends and waits for, and the
//! blobs it puts and gets. `Node` is one over a node's HTTP API, each question and frame signed by its key.
use std::cell::RefCell;
use std::sync::Arc;

use abi::bulk::{self, Bulk, Step};
use abi::chain::Layer;
use abi::{Outcome, Receipt, Refusal, Roles, role};
use blob::contract::{Entry, Op, Query, Reply};
use chain_frame::frame::{Frame, Signing as _};
use ducklink::ChainId;
use error::Error;
use files_contract::BlobId;
use keyscheme::Signer;
use node_client::Client;
use node_wire::Status;

const CLIENT: &str = concat!("ducktape-sealed/", env!("CARGO_PKG_VERSION"));

/// How a sent op ended.
pub enum Landed {
    Applied(Vec<u8>),
    Refused(Error),
    /// No answer says whether a block carried it.
    Unknown(Error),
}

impl Landed {
    pub fn applied(self) -> Result<Vec<u8>, Error> {
        match self {
            Landed::Applied(output) => Ok(output),
            Landed::Refused(error) | Landed::Unknown(error) => Err(error),
        }
    }
}

/// An op of a program as a step of one act.
pub fn step(program: &str, op: Vec<u8>) -> Step {
    Step {
        target: program.to_owned(),
        payload: op,
        fills: Vec::new(),
    }
}

/// Steps as one op, which the network keeps whole or not at all.
pub fn as_one(mut steps: Vec<Step>) -> (String, Vec<u8>) {
    match steps.pop() {
        Some(only) if steps.is_empty() => (only.target, only.payload),
        last => {
            steps.extend(last);
            (bulk::PROGRAM.to_owned(), abi::encode(&Bulk { steps }))
        }
    }
}

pub trait Net: 'static {
    fn signer(&self) -> &dyn Signer;
    fn ask(&self, program: &str, query: Vec<u8>) -> impl Future<Output = Result<Vec<u8>, Error>>;
    /// Which program fills each role.
    fn roles(&self) -> impl Future<Output = Result<Roles, Error>>;
    fn send_as(
        &self,
        signer: &dyn Signer,
        program: &str,
        op: Vec<u8>,
    ) -> impl Future<Output = Landed>;

    fn send(&self, program: &str, op: Vec<u8>) -> impl Future<Output = Landed> {
        self.send_as(self.signer(), program, op)
    }

    /// Puts bodies in one op, and names the blobs in their order.
    fn put_all(
        &self,
        kind: &str,
        bodies: Vec<Vec<u8>>,
    ) -> impl Future<Output = Result<Vec<BlobId>, Error>>;

    fn put(&self, kind: &str, body: Vec<u8>) -> impl Future<Output = Result<BlobId, Error>> {
        async move {
            let put = self.put_all(kind, vec![body]).await?;
            let only = put.into_iter().next();
            only.ok_or_else(|| Error::new("wrong_state", "nothing was put"))
        }
    }

    fn get(&self, id: BlobId) -> impl Future<Output = Result<Vec<u8>, Error>>;
    /// Ends this account's own custody of blobs it put that a program holds by now.
    fn taken(&self, blobs: Vec<BlobId>) -> impl Future<Output = Result<(), Error>>;
    /// Sends steps as one act, and ends this account's own custody of the blobs they name in it.
    fn act(&self, steps: Vec<Step>, names: Vec<BlobId>) -> impl Future<Output = Landed>;
    /// Ends this account's custody of blobs of a kind that one op put and no program holds.
    fn takes_back(&self, kind: &str, blobs: Vec<BlobId>)
    -> impl Future<Output = Result<(), Error>>;
}

pub struct Node {
    client: Client,
    key: Arc<dyn Signer>,
    put: RefCell<Vec<u64>>,
}

fn failed(error: node_client::Error) -> Error {
    match error {
        node_client::Error::Refused(refusal) => program::kernel::error_from(refusal),
        other => Error::new("node_failed", other.to_string()),
    }
}

impl Node {
    pub fn at(address: String, key: Arc<dyn Signer>) -> Self {
        Self {
            client: Client::new(address).asking_as(key.clone()),
            key,
            put: RefCell::default(),
        }
    }

    async fn holds_what_it_put(&self) -> Result<(), Error> {
        let put = self.put.take();
        if put.is_empty() {
            return Ok(());
        }
        let (_, keeps) = self.blobs().await?;
        for bundle in put {
            let held = self.client.held(&keeps, bundle, &*self.key);
            held.await.map_err(failed)?;
        }
        Ok(())
    }

    /// The network's name and the salt its first block gives it, as a link spells the two.
    pub async fn chain_id(&self) -> Result<String, Error> {
        let status = self.client.status().await.map_err(failed)?;
        let chain = ChainId::of(&status.network, &status.genesis);
        let chain = chain.ok_or_else(|| {
            Error::new(
                "wrong_state",
                format!("{:?} is no network's name", status.network),
            )
        })?;
        Ok(chain.to_string())
    }

    /// The network's status, and the program that keeps its blobs.
    async fn blobs(&self) -> Result<(Status, String), Error> {
        let status = self.client.status().await.map_err(failed)?;
        let keeps = status.roles.bound(role::BLOBS);
        let keeps = keeps.map_err(program::kernel::error_from)?.to_owned();
        Ok((status, keeps))
    }

    fn signed(
        signer: &dyn Signer,
        status: &Status,
        program: &str,
        op: Vec<u8>,
    ) -> Result<Frame, Error> {
        let salt = getrandom::u64().map_err(|error| Error::new("no_randomness", error.to_string()));
        Ok(Frame::sign_as(
            CLIENT,
            signer,
            status.network.as_bytes(),
            status.anchor(),
            Some(salt?),
            program,
            op,
        ))
    }
}

/// What a refused op says: of ops sent as one, the words of the program that refused its own.
fn refusal_of(program: &str, refusal: Refusal, mut nested: Vec<Receipt>) -> Refusal {
    let refused = (program == bulk::PROGRAM).then(|| nested.pop()).flatten();
    match refused.map(|step| step.outcome) {
        Some(Outcome::Rejected(by_its_program)) => by_its_program,
        _ => refusal,
    }
}

fn ended(landed: Result<(u64, Receipt), node_client::Error>) -> Landed {
    let landed = landed.map(|(_, receipt)| match receipt.outcome {
        Outcome::Rejected(refusal) => Err(refusal_of(&receipt.program, refusal, receipt.nested)),
        Outcome::Applied { output } => Ok(output),
    });
    match landed {
        Ok(Ok(output)) => Landed::Applied(output),
        Ok(Err(refusal)) => Landed::Refused(program::kernel::error_from(refusal)),
        Err(error @ (node_client::Error::Refused(_) | node_client::Error::Unlanded)) => {
            Landed::Refused(failed(error))
        }
        Err(error) => Landed::Unknown(Error::new(
            "node_failed",
            format!("no answer came back, so this may have landed: {error}"),
        )),
    }
}

impl Net for Node {
    async fn roles(&self) -> Result<Roles, Error> {
        Ok(self.client.status().await.map_err(failed)?.roles)
    }

    fn signer(&self) -> &dyn Signer {
        &*self.key
    }

    async fn ask(&self, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
        let asked = self.client.ask(Layer::Confirmed, program, query);
        asked.await.map_err(failed)
    }

    async fn send_as(&self, signer: &dyn Signer, program: &str, op: Vec<u8>) -> Landed {
        if let Err(error) = self.holds_what_it_put().await {
            return Landed::Refused(error);
        }
        let signed = match self.client.status().await.map_err(failed) {
            Ok(status) => Self::signed(signer, &status, program, op),
            Err(error) => Err(error),
        };
        match signed {
            Ok(frame) => ended(self.client.land(&frame).await),
            Err(error) => Landed::Refused(error),
        }
    }

    async fn put_all(&self, kind: &str, bodies: Vec<Vec<u8>>) -> Result<Vec<BlobId>, Error> {
        let framed = bodies.iter().map(|body| blob::frame(kind, body));
        let framed: Vec<Vec<u8>> = framed
            .collect::<Result<_, _>>()
            .map_err(program::kernel::error_from)?;
        let entry = |framed: &Vec<u8>| {
            Entry::of(framed)
                .ok_or_else(|| Error::new("wrong_state", "a framed blob does not read back"))
        };
        let blobs: Vec<Entry> = framed.iter().map(entry).collect::<Result<_, _>>()?;
        let ids = blobs.iter().map(|entry| entry.id).collect();
        let (status, keeps) = self.blobs().await?;
        let op = abi::encode(&Op::Put { blobs });
        let frame = Self::signed(&*self.key, &status, &keeps, op)?;
        let landed = self.client.land_framed(&frame, framed).await;
        let bundle = abi::decode(&ended(landed).applied()?).map_err(program::kernel::error_from)?;
        self.put.borrow_mut().push(bundle);
        Ok(ids)
    }

    async fn get(&self, id: BlobId) -> Result<Vec<u8>, Error> {
        let framed = self.client.blob(id).await.map_err(failed)?;
        let body = framed.and_then(|framed| Some(blob::parse(&framed)?.1.to_vec()));
        body.ok_or_else(|| Error::new("not_found", "the network holds these bytes no more"))
    }

    async fn taken(&self, blobs: Vec<BlobId>) -> Result<(), Error> {
        let (_, keeps) = self.blobs().await?;
        let op = abi::encode(&Op::Taken { blobs });
        self.send(&keeps, op).await.applied().map(drop)
    }

    async fn act(&self, mut steps: Vec<Step>, names: Vec<BlobId>) -> Landed {
        if !names.is_empty() {
            let keeps = match self.blobs().await {
                Ok((_, keeps)) => keeps,
                Err(error) => return Landed::Refused(error),
            };
            let taken = Op::Taken { blobs: names };
            steps.push(step(&keeps, abi::encode(&taken)));
        }
        let (program, op) = as_one(steps);
        self.send(&program, op).await
    }

    async fn takes_back(&self, kind: &str, blobs: Vec<BlobId>) -> Result<(), Error> {
        let Some(blob) = blobs.first().copied() else {
            return Ok(());
        };
        let (_, keeps) = self.blobs().await?;
        let held = self.ask(&keeps, abi::encode(&Query::Held { blob })).await?;
        let held = abi::decode(&held).map_err(program::kernel::error_from)?;
        let Reply::Held(Some(held)) = held else {
            return Ok(());
        };
        let release = Op::Release {
            from: held.bundle,
            to: held.bundle + 1,
            kind: kind.to_owned(),
        };
        let sent = self.send(&keeps, abi::encode(&release));
        sent.await.applied().map(drop)
    }
}
