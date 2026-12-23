//! The files placement as a files device: the halo's secrets keep its member and index, its
//! randomness seeds it, its key signs its device entry, its submits are the node's own frames and
//! its queries read programs over rows the halo proved, asked as the node.
use abi::role::halo::{HOLD, PLACEMENT, Placement, QUERY, QueryAsk, SECRETS, SUBMIT, SecretAsk};
use borsh::BorshDeserialize;
use error::Error;
use files_sealed::FilesHost;
use mls_view::{Device, Store, fault};
use program::kernel::error_from;
use program::{Ask, Ctx, Interface};
use sha2::{Digest, Sha256};

pub struct Node {
    pub ctx: Ctx,
    pub key: Vec<u8>,
}

fn decoded<T: BorshDeserialize>(bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes).map_err(error_from)
}

pub fn secret_name(name: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    format!("files-{}", abi::hex(&digest))
}

pub async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    decoded(&ctx.call_raw(PLACEMENT, Vec::new()).await?)
}

impl Node {
    async fn secrets<T: BorshDeserialize>(&self, ask: SecretAsk) -> Result<T, Error> {
        decoded(&self.ctx.call_raw(SECRETS, abi::encode(&ask)).await?)
    }

    async fn submitted(&self, program: &str, op: Vec<u8>) -> Result<Vec<u8>, Error> {
        let asked = (program.to_owned(), op);
        self.ctx.call_raw(SUBMIT, abi::encode(&asked)).await
    }

    pub async fn hold(&self) -> Result<(), Error> {
        self.ctx.call_raw(HOLD, Vec::new()).await.map(drop)
    }
}

impl Store for Node {
    type Turn = ();

    async fn random32(&self) -> Result<[u8; 32], Error> {
        let drawn: Vec<u8> = self.secrets(SecretAsk::Random { len: 32 }).await?;
        drawn
            .try_into()
            .map_err(|_| fault("the halo's randomness answered another length"))
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        let name = secret_name(name);
        let made: Vec<u8> = self.secrets(SecretAsk::Make { name, len: 32 }).await?;
        made.try_into()
            .map_err(|_| fault("the halo kept a secret of another length"))
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        let name = secret_name(name);
        self.secrets(SecretAsk::Get { name }).await
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        let name = secret_name(name);
        let ask = SecretAsk::Put { name, value };
        self.ctx
            .call_raw(SECRETS, abi::encode(&ask))
            .await
            .map(drop)
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        let name = secret_name(name);
        let ask = SecretAsk::Remove { name };
        self.ctx
            .call_raw(SECRETS, abi::encode(&ask))
            .await
            .map(drop)
    }

    async fn shares_turns(&self) -> bool {
        false
    }

    async fn turn(&self, _name: &str) -> Result<(), Error> {
        Ok(())
    }

    fn log(&self, line: &str) {
        self.ctx.event(line.as_bytes().to_vec());
    }
}

impl Device for Node {
    const KIND: identity_contract::DeviceKind = identity_contract::DeviceKind::Node;

    async fn chain_id(&self) -> Result<String, Error> {
        String::from_utf8(self.ctx.env().chain_id.clone())
            .map_err(|_| fault("this network's id is not text"))
    }

    async fn sign(&self, purpose: &str, message: Vec<u8>) -> Result<Vec<u8>, Error> {
        let purpose = purpose.to_owned();
        self.secrets(SecretAsk::Sign { purpose, message }).await
    }

    async fn submit(&self, op: identity_contract::Op) -> Result<(), Error> {
        self.submitted(identity_contract::PROGRAM, abi::encode(&op))
            .await
            .map(drop)
    }

    async fn query<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let query: <A::Program as Interface>::Query = ask.into();
        let program = <A::Program as Interface>::NAME;
        let asked = QueryAsk {
            program: program.into(),
            query: abi::encode(&query),
        };
        let answer = self.ctx.call_raw(QUERY, abi::encode(&asked)).await?;
        let reply: <A::Program as Interface>::Reply = decoded(&answer)?;
        A::answer(reply)
            .ok_or_else(|| program::wrong_state(format!("{program} answered another query")))
    }
}

impl FilesHost for Node {
    async fn submit_files(&self, op: files_contract::Op) -> Result<Vec<u8>, Error> {
        self.submitted(files_contract::PROGRAM, abi::encode(&op))
            .await
    }
}
