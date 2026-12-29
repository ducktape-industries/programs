//! An agent with no key of its own, in the shell a workspace gave it: the `ducktape` there asks and
//! sends as the agent, in JSON. So a value it made is sealed here and put, and it opens none.
use std::io::Write as _;
use std::process::Command;

use abi::section::schema::Types;
use borsh::schema::BorshSchemaContainer;
use borsh::{BorshSchema, schema_container_of};
use error::Error;
use mls_keys::mls_member::random;
use program::{Ask, Interface};
use secrets_contract::{BlobId, COPY_KIND, Op, PROGRAM};
use secrets_sealed::{Client, Unlanded, copies_in};
use serde_json::{Value, json};

use crate::stop::Stop;

/// What `ducktape` answers to these words: its line, or why it refused.
pub type Says = Box<dyn Fn(&[&str]) -> Result<String, Error>>;

pub struct Lent {
    chain: String,
    says: Says,
}

/// Its refusal, printed as `ducktape: code: message`.
fn refusal(printed: &str) -> Error {
    let said = printed.trim();
    let said = said.strip_prefix("ducktape: ").unwrap_or(said);
    match said.split_once(": ") {
        Some((code, message)) if !code.contains(' ') => Error::new(code, message),
        _ => Error::new("node_failed", said),
    }
}

fn ducktape(words: &[&str]) -> Result<String, Error> {
    let ran = Command::new("ducktape").args(words).output();
    let ran = ran.map_err(|error| Error::new("node_failed", format!("ducktape: {error}")))?;
    match ran.status.success() {
        true => Ok(String::from_utf8_lossy(&ran.stdout).into_owned()),
        false => Err(refusal(&String::from_utf8_lossy(&ran.stderr))),
    }
}

fn misread(why: impl std::fmt::Display) -> Error {
    Error::new("wrong_state", format!("ducktape's answer: {why}"))
}

pub fn as_json(schema: &BorshSchemaContainer, bytes: &[u8]) -> Result<Value, Error> {
    let of = Types::declaration(schema);
    borsh_json::decode(schema, of, "asked", bytes).map_err(misread)
}

pub fn as_borsh(schema: &BorshSchemaContainer, value: &Value) -> Result<Vec<u8>, Error> {
    let of = Types::declaration(schema);
    borsh_json::encode(schema, of, "answered", value).map_err(misread)
}

/// The shapes of a program's questions and answers, of the two that sealing a value asks.
fn shapes_of(program: &str) -> Result<[BorshSchemaContainer; 2], Error> {
    fn of<I>() -> [BorshSchemaContainer; 2]
    where
        I: Interface<Query: BorshSchema, Reply: BorshSchema>,
    {
        [
            schema_container_of::<I::Query>(),
            schema_container_of::<I::Reply>(),
        ]
    }
    match program {
        PROGRAM => Ok(of::<secrets_contract::Contract>()),
        identity_contract::PROGRAM => Ok(of::<identity_contract::Contract>()),
        other => Err(misread(format!("{other} is not asked here"))),
    }
}

impl Lent {
    /// The shell's own, where this process runs in one that a workspace lends an account.
    pub fn to_this_shell() -> Option<Result<Self, Stop>> {
        std::env::var_os("DUCKTAPE_WORKSPACE")?;
        let chain = std::env::var("DUCKTAPE_NETWORK").ok()?;
        Some(Self::of(chain, Box::new(ducktape)))
    }

    pub fn of(chain: String, says: Says) -> Result<Self, Stop> {
        if !random::seeded() {
            let mut seed = [0; 32];
            let drawn = getrandom::fill(&mut seed);
            drawn.map_err(|error| Stop::Here(format!("no randomness: {error}")))?;
            random::seed(seed);
        }
        Ok(Self { chain, says })
    }

    fn said(&self, words: &[&str]) -> Result<Value, Error> {
        serde_json::from_str(&(self.says)(words)?).map_err(misread)
    }

    fn call(&self, program: &str, op: &Value) -> Result<(), Error> {
        self.said(&["call", program, &op.to_string()]).map(drop)
    }

    fn put_one(&self, copy: &[u8]) -> Result<BlobId, Error> {
        let kept = tempfile::NamedTempFile::new().and_then(|mut file| {
            file.write_all(copy)?;
            Ok(file)
        });
        let kept = kept.map_err(|error| Error::new("not_written", error.to_string()))?;
        let path = kept.path().to_string_lossy();
        let said = self.said(&["blob", "put", COPY_KIND, &path])?;
        let named = as_borsh(&schema_container_of::<BlobId>(), &said["in_network_call"])?;
        abi::decode(&named).map_err(misread)
    }

    fn lands(&self, ops: &[Op], copies: &[BlobId]) -> Result<(), Error> {
        let shape = schema_container_of::<Op>();
        for op in ops {
            self.call(PROGRAM, &as_json(&shape, &abi::encode(op))?)?;
        }
        self.call(
            BLOBS,
            &json!({ "taken": { "blobs": self.spelled(copies)? } }),
        )
    }

    fn spelled(&self, copies: &[BlobId]) -> Result<Value, Error> {
        as_json(
            &schema_container_of::<Vec<BlobId>>(),
            &abi::encode(&copies.to_vec()),
        )
    }

    /// Lets each copy go that a `blob put` here brought and no program holds.
    fn takes_back(&self, copies: &[BlobId]) -> Result<(), Error> {
        for copy in copies {
            let blob = as_json(&schema_container_of::<BlobId>(), &abi::encode(copy))?;
            let held = json!({ "held": { "blob": blob } }).to_string();
            let held = self.said(&["query", BLOBS, &held])?;
            let Some(from) = held["reply"]["held"]["bundle"].as_u64() else {
                continue;
            };
            let release = json!({ "from": from, "to": from + 1, "kind": COPY_KIND });
            self.call(BLOBS, &json!({ "release": release }))?;
        }
        Ok(())
    }
}

/// The program that keeps the network's blobs, by the name the shell's `ducktape` knows it by.
const BLOBS: &str = "blobs";

impl Client for Lent {
    async fn network(&self) -> Result<Vec<u8>, Error> {
        Ok(mls_view::network(&self.chain).into_bytes())
    }

    async fn answer<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let query: <A::Program as Interface>::Query = ask.into();
        let program = <A::Program as Interface>::NAME;
        let [asked, answered] = shapes_of(program)?;
        let query = as_json(&asked, &abi::encode(&query))?;
        let said = self.said(&["query", program, &query.to_string()])?;
        let reply = as_borsh(&answered, &said["reply"])?;
        let reply = abi::decode(&reply).map_err(misread)?;
        A::answer(reply).ok_or_else(|| misread("it is of another question"))
    }

    async fn put(&self, copies: Vec<Vec<u8>>) -> Result<Vec<BlobId>, Error> {
        copies.iter().map(|copy| self.put_one(copy)).collect()
    }

    /// One op after another, since the shell sends each alone: a later one refused leaves the earlier.
    async fn land(&self, ops: Vec<Op>) -> Result<(), Unlanded> {
        let copies = copies_in(&ops);
        let landed = self.lands(&ops, &copies);
        let left = (landed.as_ref().err()).and_then(|_| self.takes_back(&copies).err());
        if let Some(error) = left {
            let why = error.message;
            eprintln!("ducktape-sealed: copies nobody has stay on the network: {why}");
        }
        Ok(landed?)
    }

    /// It opens no copy, having no key.
    async fn blob(&self, _copy: &BlobId) -> Result<Vec<u8>, Error> {
        Err(Error::new(
            "wrong_state",
            "this agent has no key of its own",
        ))
    }
}
