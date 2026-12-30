//! The two contexts a program's entry points receive. Every method is one
//! host call: on wasm32 through the `ducktape.*` imports, natively through
//! the [`MockHost`](crate::MockHost) the context was made over. The read
//! surface is defined once, on [`QueryCtx`]; an [`ExecCtx`] derefs to it and
//! adds the writes, so anything that reads takes `&QueryCtx` and accepts
//! either.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::Rc;

use abi::open::Open;
use abi::stowed::{Readers, Stowage, Stowed, Unstowed};
use abi::{
    Blob, BlobHeader, BlobId, CryptoOp, CryptoReply, Entry, HashKind, HostOp, HostReply, Message,
    Root, Scheme,
};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::since::{Ask, ask};
use crate::{
    AccountNumber, Env, Error, FrameId, MessageId, Origin, Principal, ProgramId, Range, Ticket,
};

/// Why a frame of a key on no account is refused.
pub const OF_NO_ACCOUNT: &str = "a write acts as an account, and this frame holds none";

/// What serves a frame's asks of the host in place of the host itself.
pub(crate) type Serves = Rc<dyn Fn(&Frame, HostOp) -> HostReply>;

pub(crate) struct Frame {
    env: RefCell<Rc<Env>>,
    reads_for: Cell<Option<AccountNumber>>,
    served_by: RefCell<Option<Serves>>,
    #[cfg(not(target_arch = "wasm32"))]
    ending: Cell<Option<crate::ends::When>>,
    #[cfg(not(target_arch = "wasm32"))]
    claimed: RefCell<std::collections::BTreeSet<String>>,
    #[cfg(not(target_arch = "wasm32"))]
    host: crate::MockHost,
    in_op: bool,
}

impl Frame {
    pub(crate) fn env(&self) -> Rc<Env> {
        self.env.borrow().clone()
    }

    pub(crate) fn move_to(&self, env: Env) {
        *self.env.borrow_mut() = Rc::new(env);
    }

    pub(crate) fn read_for(&self, account: AccountNumber) {
        self.reads_for.set(Some(account));
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn ending(&self) -> Option<crate::ends::When> {
        self.ending.get()
    }

    /// Whether an answer is being given with the rows it is read from.
    pub(crate) fn is_written_down(&self) -> bool {
        self.served_by.borrow().is_some()
    }

    pub(crate) fn served_by<T>(&self, serves: Serves, run: impl FnOnce() -> T) -> T {
        self.served_by.replace(Some(serves));
        let ran = run();
        self.served_by.replace(None);
        ran
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn claimed(&self) -> std::collections::BTreeSet<String> {
        self.claimed.borrow().clone()
    }

    pub(crate) fn host(&self, ask: Ask) -> HostReply {
        let op = ask.op();
        let serves = self.served_by.borrow().clone();
        match serves {
            Some(serves) => serves(self, op),
            None => self.called(op),
        }
    }

    pub(crate) fn called(&self, op: HostOp) -> HostReply {
        #[cfg(target_arch = "wasm32")]
        return ffi::host(&op);
        #[cfg(not(target_arch = "wasm32"))]
        return self.host.serve(&self.env(), self.in_op, op);
    }
}

/// A query's context: the env and the reads. It has no write methods.
pub struct QueryCtx {
    frame: Rc<Frame>,
    as_of: AsOf,
}

#[derive(Clone, Copy)]
enum AsOf {
    ThisFrame,
    TheLastBlock,
}

/// An execute's (or init's) context: every read of [`QueryCtx`] and the
/// writes: state, blobs, and what leaves the program (`emit`, `event`,
/// `set_return_data`).
pub struct ExecCtx {
    reads: QueryCtx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The target's refusal fails this whole frame.
    None,
    /// The target's refusal undoes its writes and comes back as the
    /// reply; the reply's refusal fails the frame, its Ok absorbs it.
    Wanted,
}

impl ExecCtx {
    pub(crate) fn again(&self) -> ExecCtx {
        ExecCtx {
            reads: QueryCtx {
                frame: self.reads.frame.clone(),
                as_of: self.reads.as_of,
            },
        }
    }
}

impl Deref for ExecCtx {
    type Target = QueryCtx;

    fn deref(&self) -> &QueryCtx {
        &self.reads
    }
}

#[cfg(target_arch = "wasm32")]
mod ffi {
    use abi::{HostOp, HostReply};

    #[link(wasm_import_module = "ducktape")]
    unsafe extern "C" {
        fn host_call(ptr: u32, len: u32) -> u32;
        fn host_take(ptr: u32);
    }

    pub(super) fn host(op: &HostOp) -> HostReply {
        let request = abi::encode(op);
        let len = unsafe { host_call(request.as_ptr() as u32, request.len() as u32) };
        let mut reply = vec![0u8; len as usize];
        unsafe { host_take(reply.as_mut_ptr() as u32) };
        match abi::decode(&reply) {
            Ok(reply) => reply,
            Err(fault) => panic!("{fault}"),
        }
    }
}

fn carried<T>(row: &[u8]) -> Open<T> {
    match abi::decode(row) {
        Ok(framed) => framed,
        Err(refusal) => panic!("host answered a row with no frame: {}", refusal.sentence),
    }
}

fn protocol(expected: &str, got: HostReply) -> ! {
    panic!("host answered {got:?} where {expected} was expected")
}

#[cfg(target_arch = "wasm32")]
impl QueryCtx {
    pub(crate) fn new(env: Env) -> QueryCtx {
        QueryCtx::framed(env, false)
    }

    fn framed(env: Env, in_op: bool) -> QueryCtx {
        let env = RefCell::new(Rc::new(env));
        QueryCtx {
            frame: Rc::new(Frame {
                env,
                reads_for: Cell::new(None),
                served_by: RefCell::default(),
                in_op,
            }),
            as_of: AsOf::ThisFrame,
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl ExecCtx {
    pub(crate) fn new(env: Env) -> ExecCtx {
        ExecCtx {
            reads: QueryCtx::framed(env, true),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl QueryCtx {
    pub fn mock_host(&self) -> &crate::MockHost {
        &self.frame.host
    }

    pub(crate) fn over(host: crate::MockHost, env: Env) -> QueryCtx {
        QueryCtx::framed(host, env, false)
    }

    fn framed(host: crate::MockHost, env: Env, in_op: bool) -> QueryCtx {
        let env = RefCell::new(Rc::new(env));
        QueryCtx {
            frame: Rc::new(Frame {
                env,
                reads_for: Cell::new(None),
                served_by: RefCell::default(),
                ending: Cell::new(None),
                claimed: RefCell::default(),
                host,
                in_op,
            }),
            as_of: AsOf::ThisFrame,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl ExecCtx {
    pub(crate) fn over(host: crate::MockHost, env: Env) -> ExecCtx {
        ExecCtx {
            reads: QueryCtx::framed(host, env, true),
        }
    }
}

impl QueryCtx {
    /// Who called, at what height and time, on which chain.
    pub fn env(&self) -> Rc<Env> {
        self.frame.env()
    }

    /// The account the asking program says this query is for
    /// ([`reads_for`](crate::reads_for)): a claim, which identity judges.
    pub fn reads_for(&self) -> Option<AccountNumber> {
        self.frame.reads_for.get()
    }

    // Whether these are the reads of an op, which a block runs: it is refused what no block reads.
    pub fn in_op(&self) -> bool {
        self.frame.in_op
    }

    pub(crate) fn frame(&self) -> &Rc<Frame> {
        &self.frame
    }

    fn host(&self, ask: Ask) -> HostReply {
        self.frame.host(ask)
    }

    fn done(&self, ask: Ask) {
        match self.host(ask) {
            HostReply::Done => {}
            other => protocol("done", other),
        }
    }

    /// This program's value at `key`, as this frame sees it: its own writes
    /// so far included. Keys are this program's alone; another program's
    /// state is read by [`query`](QueryCtx::query)ing it.
    pub fn get(&self, key: impl AsRef<[u8]>) -> Option<Vec<u8>> {
        if let AsOf::TheLastBlock = self.as_of {
            return self.committed_get(key);
        }
        match self.host(ask!(HostOp::Get(key.as_ref().to_vec()))) {
            HostReply::Value(value) => value,
            other => protocol("value", other),
        }
    }

    /// The entries `range` admits, in its order, as this frame sees them.
    /// `store`'s tables build the range (`prefix_of`, `below`, a page).
    pub fn scan(&self, range: Range) -> Vec<Entry> {
        if let AsOf::TheLastBlock = self.as_of {
            return self.committed_scan(range);
        }
        match self.host(ask!(HostOp::Scan(range.into()))) {
            HostReply::Entries(entries) => entries,
            other => protocol("entries", other),
        }
    }

    pub fn as_committed(&self) -> QueryCtx {
        QueryCtx {
            frame: self.frame.clone(),
            as_of: AsOf::TheLastBlock,
        }
    }

    /// [`get`](QueryCtx::get) as of the last committed block: none of this
    /// block's writes, this frame's own included.
    pub fn committed_get(&self, key: impl AsRef<[u8]>) -> Option<Vec<u8>> {
        match self.host(ask!(HostOp::CommittedGet(key.as_ref().to_vec()))) {
            HostReply::Value(value) => value,
            other => protocol("value", other),
        }
    }

    /// [`scan`](QueryCtx::scan) as of the last committed block.
    pub fn committed_scan(&self, range: Range) -> Vec<Entry> {
        match self.host(ask!(HostOp::CommittedScan(range.into()))) {
            HostReply::Entries(entries) => entries,
            other => protocol("entries", other),
        }
    }

    /// [`get`](QueryCtx::get), the value decoded from borsh; a value that
    /// does not decode is an error, never a panic.
    pub fn record<T: BorshDeserialize>(&self, key: impl AsRef<[u8]>) -> Result<Option<T>, Error> {
        self.get(key)
            .map(|bytes| abi::decode(&bytes).map_err(crate::kernel::error_from))
            .transpose()
    }

    /// [`scan`](QueryCtx::scan), each value decoded from borsh beside its raw key.
    pub fn records<T: BorshDeserialize>(&self, range: Range) -> Result<Vec<(Vec<u8>, T)>, Error> {
        self.scan(range)
            .into_iter()
            .map(|entry| {
                Ok((
                    entry.key,
                    abi::decode(&entry.value).map_err(crate::kernel::error_from)?,
                ))
            })
            .collect()
    }

    /// A blob by id, whole: its kind and body; [`blob_read`](QueryCtx::blob_read)
    /// reads a slice.
    pub fn blob_get(&self, id: BlobId) -> Option<Blob> {
        match self.host(ask!(HostOp::BlobGet(id))) {
            HostReply::Blob(blob) => blob,
            other => protocol("blob", other),
        }
    }

    /// A blob's kind and length, without its body.
    pub fn blob_stat(&self, id: BlobId) -> Option<BlobHeader> {
        match self.host(ask!(HostOp::BlobStat(id))) {
            HostReply::BlobHeader(header) => header,
            other => protocol("blob header", other),
        }
    }

    /// Up to `len` bytes of a blob's body from `offset` (fewer at its end).
    pub fn blob_read(&self, id: BlobId, offset: u64, len: u64) -> Option<Vec<u8>> {
        match self.host(ask!(HostOp::BlobRead { id, offset, len })) {
            HostReply::Value(bytes) => bytes,
            other => protocol("value", other),
        }
    }

    // `blob_read` for a kind this program says no block of its reads (`blob_unread`): a block is
    // refused the body once the network keeps it in storages, and told so here.
    pub fn blob_read_stowed(
        &self,
        id: BlobId,
        offset: u64,
        len: u64,
    ) -> Result<Option<Vec<u8>>, Error> {
        self.valued(ask!(HostOp::BlobRead { id, offset, len }))
    }

    // What the network keeps of a stowed blob: one a program holding it says no block of its reads,
    // on a network with a storage. None for any other blob. A query that asks it traps on a halo
    // built before protocol version Stowed, which runs queries itself.
    pub fn blob_stowed(&self, id: BlobId) -> Option<Open<Stowed>> {
        match self.valued(ask!(HostOp::BlobStowed(id))) {
            Ok(row) => row.map(|row| carried(&row)),
            Err(error) => panic!("{error:?}"),
        }
    }

    // How the node that answers is with the bodies no block reads, which a block is refused.
    pub fn blob_stowage(&self) -> Result<Open<Stowage>, Error> {
        let row = self.valued(ask!(HostOp::BlobStowage))?;
        let none = || Open::of(&Stowage::default());
        Ok(row.map_or_else(none, |row| carried(&row)))
    }

    // The programs whose blocks read bodies every holder says no block reads, by the code they run
    // now: once the network lists a storage they are refused them.
    pub fn blob_readers(&self) -> Open<Readers> {
        match self.valued(ask!(HostOp::BlobReaders)) {
            Ok(row) => row.map_or_else(|| Open::of(&Readers::default()), |row| carried(&row)),
            Err(error) => panic!("{error:?}"),
        }
    }

    fn valued(&self, asked: Ask) -> Result<Option<Vec<u8>>, Error> {
        match self.host(asked) {
            HostReply::Value(value) => Ok(value),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("value", other),
        }
    }

    pub fn client(&self) -> Option<String> {
        match self.host(ask!(HostOp::Client)) {
            HostReply::Client(client) => client,
            other => protocol("client", other),
        }
    }

    /// `program`'s state root as of the last committed block; `None` for a program the chain
    /// does not run. A mock answers a zero root for each program it seats.
    pub fn root(&self, program: impl Into<ProgramId>) -> Option<Root> {
        match self.host(ask!(HostOp::Root(program.into()))) {
            HostReply::Root(root) => root,
            other => protocol("root", other),
        }
    }

    /// Another program's answer to `request`, raw. A query reads: it moves
    /// no state and runs in this frame.
    pub fn query_raw(
        &self,
        program: impl Into<ProgramId>,
        request: impl Into<Vec<u8>>,
    ) -> Result<Vec<u8>, Error> {
        match self.host(ask!(HostOp::Query {
            program: program.into(),
            request: request.into(),
        })) {
            HostReply::Query(answer) => answer.map_err(crate::kernel::error_from),
            other => protocol("query answer", other),
        }
    }

    pub fn resource(
        &self,
        program: impl Into<ProgramId>,
        key: impl Into<String>,
    ) -> Result<crate::Resource, Error> {
        match self.host(ask!(HostOp::Resource {
            program: program.into(),
            key: key.into(),
        })) {
            HostReply::Query(answer) => {
                let bytes = answer.map_err(crate::kernel::error_from)?;
                abi::decode(&bytes).map_err(crate::kernel::error_from)
            }
            other => protocol("resource answer", other),
        }
    }

    /// Another program's answer to `request`, borsh both ways.
    pub fn query<Q: BorshSerialize, R: BorshDeserialize>(
        &self,
        program: impl Into<ProgramId>,
        request: &Q,
    ) -> Result<R, Error> {
        abi::decode(&self.query_raw(program, abi::encode(request))?)
            .map_err(crate::kernel::error_from)
    }

    /// What whichever program fills a role answers to one question of it, `ask::Changes { .. }` say.
    pub fn ask_role<A: crate::Ask>(&self, ask: A) -> Result<A::Reply, Error> {
        let role = <A::Program as crate::Interface>::ROLE;
        let env = self.env();
        let program = env.role(role.unwrap_or(<A::Program as crate::Interface>::NAME))?;
        let answer: <A::Program as crate::Interface>::Reply = self.query(program, &ask.into())?;
        A::answer(answer)
            .ok_or_else(|| crate::unexpected_reply(program, A::ROUTE, &"another question's answer"))
    }

    pub fn replay(&self, replay: abi::session::Replay) -> Result<Root, Error> {
        match self.host(ask!(HostOp::Replay(replay))) {
            HostReply::Root(Some(root)) => Ok(root),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("root", other),
        }
    }

    /// The SHA-256 of `bytes`, computed by the host.
    pub fn sha256(&self, bytes: impl Into<Vec<u8>>) -> [u8; 32] {
        match self.host(ask!(HostOp::Crypto(CryptoOp::Sha256(bytes.into())))) {
            HostReply::Crypto(CryptoReply::Digest(digest)) => digest,
            other => protocol("digest", other),
        }
    }

    /// Whether `signature` signs `message` under `namespace` for `key` in
    /// `scheme`. Natively the `MockHost`'s `verifier` decides, and with none
    /// set the check is refused.
    pub fn verify(
        &self,
        scheme: Scheme,
        key: impl Into<Vec<u8>>,
        namespace: impl Into<Vec<u8>>,
        message: impl Into<Vec<u8>>,
        signature: impl Into<Vec<u8>>,
    ) -> Result<bool, Error> {
        match self.host(ask!(HostOp::Crypto(CryptoOp::Verify {
            scheme,
            key: key.into(),
            namespace: namespace.into(),
            message: message.into(),
            signature: signature.into(),
        }))) {
            HostReply::Crypto(CryptoReply::Verified(valid)) => Ok(valid),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("verdict", other),
        }
    }

    pub(crate) fn respond(&self, bytes: impl Into<Vec<u8>>) {
        self.done(ask!(HostOp::Respond(bytes.into())))
    }
}

impl ExecCtx {
    /// Who this write acts as, as the host resolved it. A signed frame whose
    /// key holds no account is refused: a person writes through an account.
    pub fn sender(&self) -> Result<Principal, Error> {
        let sender = self.env().sender.clone();
        sender.ok_or_else(|| crate::unauthorized(OF_NO_ACCOUNT))
    }

    /// Refuses a frame signed with a key that acts as no account; what a program or the chain
    /// sends passes. The first line of an `execute`, so that whoever knows only a node's address
    /// neither costs its network anything nor leaves anything in it by any op, one added later
    /// among them. An op that a key on no account sends by its nature (it joins, it lists its
    /// computer, it votes as a member) is let past this line by name, where the program can say
    /// what bounds it: founding's `tests/no_account` holds every program to both.
    pub fn signed_by_an_account(&self) -> Result<(), Error> {
        let env = self.env();
        match (&env.origin, &env.sender) {
            (Origin::Signed(_), None) => Err(crate::unauthorized(OF_NO_ACCOUNT)),
            _ => Ok(()),
        }
    }

    /// The account this write acts as ([`sender`](ExecCtx::sender) as a
    /// number): a user's, a program account or a system account. The chain
    /// itself (`Root`) is refused: a row that names an account cannot name
    /// it.
    pub fn sender_account(&self) -> Result<AccountNumber, Error> {
        match self.sender()? {
            Principal::Account(account) => Ok(account),
            Principal::Root => Err(crate::unauthorized(
                "only an account does this, not the chain",
            )),
        }
    }

    /// Writes `value` at `key` in this program's state. A refused frame's
    /// writes are undone by the host, so a rule checks, then writes.
    pub fn set(&self, key: impl Into<Vec<u8>>, value: impl Into<Vec<u8>>) {
        self.done(ask!(HostOp::Set {
            key: key.into(),
            value: value.into(),
        }))
    }

    // Writes `value` at `key` as `set` does; with a kind, the write also claims the key: when it
    // creates the key, the account the frame acts as becomes its owner, an item of that kind,
    // and the ownership role guards every later write to it. A claim on a key that already
    // holds a value is a plain write.
    pub fn set_with(
        &self,
        key: impl Into<Vec<u8>>,
        value: impl Into<Vec<u8>>,
        claim: Option<&str>,
    ) {
        let (key, value) = (key.into(), value.into());
        #[cfg(not(target_arch = "wasm32"))]
        (self.frame().claimed.borrow_mut()).extend(claim.map(str::to_owned));
        match claim {
            Some(kind) => self.done(ask!(HostOp::SetOwned {
                key,
                value,
                kind: kind.to_owned(),
            })),
            None => self.done(ask!(HostOp::Set { key, value })),
        }
    }

    /// Removes `key` from this program's state (a missing key is no error).
    pub fn delete(&self, key: impl Into<Vec<u8>>) {
        self.done(ask!(HostOp::Delete(key.into())))
    }

    /// [`set`](ExecCtx::set) the borsh of `record`; [`record`](QueryCtx::record) reads it back.
    pub fn put<T: BorshSerialize>(&self, key: impl Into<Vec<u8>>, record: &T) {
        self.set(key, abi::encode(record))
    }

    /// Stores `body` as a blob of `kind` (one word) and answers its id: the
    /// `hash` of `<kind> <len>\0<body>`, so the same bytes are one blob.
    pub fn blob_put(
        &self,
        hash: HashKind,
        kind: impl Into<String>,
        body: impl Into<Vec<u8>>,
    ) -> Result<BlobId, Error> {
        self.stored(ask!(HostOp::BlobPutAlone {
            hash,
            kind: kind.into(),
            body: body.into(),
        }))
    }

    pub fn blob_put_on(
        &self,
        hash: HashKind,
        kind: impl Into<String>,
        body: impl Into<Vec<u8>>,
        line: impl Into<Vec<u8>>,
    ) -> Result<BlobId, Error> {
        self.stored(ask!(HostOp::BlobPut {
            hash,
            kind: kind.into(),
            body: body.into(),
            line: line.into(),
        }))
    }

    pub fn blob_hold_on(&self, id: BlobId, line: impl Into<Vec<u8>>) -> Result<(), Error> {
        match self.host(ask!(HostOp::BlobHold {
            id,
            line: line.into(),
        })) {
            HostReply::Done => Ok(()),
            HostReply::Refused(refusal) if refusal.reason == crate::code::NOT_FOUND => {
                Err(self.env().unheld("blob", id))
            }
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("done", other),
        }
    }

    // Says for good that no block of this program reads the bodies of this kind it holds, those it
    // holds already too: a network with a storage may keep them there instead of on every
    // validator. A query reads them as before.
    pub fn blob_unread(&self, kind: impl Into<String>) {
        self.done(ask!(HostOp::BlobUnread { kind: kind.into() }))
    }

    // Has each of these blobs kept as its holders' words of `blob_unread` say. The program in the
    // blobs role alone, which vouches for the kinds and lengths: no body is read for it.
    pub fn blob_stow(&self, blobs: Vec<Unstowed>) -> Result<(), Error> {
        match self.host(ask!(HostOp::BlobStow { blobs })) {
            HostReply::Done => Ok(()),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("done", other),
        }
    }

    fn stored(&self, put: Ask) -> Result<BlobId, Error> {
        match self.host(put) {
            HostReply::BlobId(id) => Ok(id),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("blob id", other),
        }
    }

    // Lets go of this program's hold on the blob `id`, which its `blob_put` took: once no program
    // that put it holds it, the node drops it. A blob this program holds no hold on stays as it
    // is, as does one put before holds were kept.
    pub fn blob_release(&self, id: BlobId) {
        self.done(ask!(HostOp::BlobRelease(id)))
    }

    pub fn blob_release_lines(&self, prefix: impl Into<Vec<u8>>) {
        self.done(ask!(HostOp::BlobReleaseLines {
            prefix: prefix.into(),
        }))
    }

    /// Has `target` run `op` (its own `Op`, borsh) in this frame, once this
    /// handler returns Ok, as a message from this program. Messages run in
    /// the order emitted, each before the next, and `reply` says what the
    /// target's refusal does. [`query`](QueryCtx::query) is the read.
    pub fn emit<T: BorshSerialize>(
        &self,
        target: impl Into<ProgramId>,
        op: &T,
        reply: Reply,
    ) -> MessageId {
        self.emit_raw(target, abi::encode(op), reply)
    }

    /// [`emit`](ExecCtx::emit) with the message's bytes as they are.
    pub fn emit_raw(
        &self,
        target: impl Into<ProgramId>,
        payload: impl Into<Vec<u8>>,
        reply: Reply,
    ) -> MessageId {
        self.send(Message {
            target: target.into(),
            payload: payload.into(),
            reply: reply == Reply::Wanted,
            acting: None,
        })
    }

    pub fn emit_as<T: BorshSerialize>(
        &self,
        account: AccountNumber,
        target: impl Into<ProgramId>,
        op: &T,
        reply: Reply,
    ) -> MessageId {
        self.emit_raw_as(account, target, abi::encode(op), reply)
    }

    pub fn emit_raw_as(
        &self,
        account: AccountNumber,
        target: impl Into<ProgramId>,
        payload: impl Into<Vec<u8>>,
        reply: Reply,
    ) -> MessageId {
        self.send(Message {
            target: target.into(),
            payload: payload.into(),
            reply: reply == Reply::Wanted,
            acting: Some(account),
        })
    }

    fn send(&self, message: Message) -> MessageId {
        match self.host(ask!(HostOp::Emit(message))) {
            HostReply::Item(item) => item.into(),
            other => protocol("item", other),
        }
    }

    /// Adds `payload` to this call's receipt: a record for readers of the
    /// chain, not state any program reads back.
    pub fn event(&self, payload: impl Into<Vec<u8>>) {
        self.done(ask!(HostOp::Event(payload.into())))
    }

    /// The execute's return value (the last one set wins). An op that waits sets it after its last
    /// await: what it set before one is lost, and `MockChain` panics there.
    pub fn set_return_data(&self, bytes: impl Into<Vec<u8>>) {
        self.done(ask!(HostOp::Output(bytes.into())))
    }

    pub fn note_ending(&self, when: crate::ends::When) {
        #[cfg(target_arch = "wasm32")]
        let _ = when;
        #[cfg(not(target_arch = "wasm32"))]
        self.frame().ending.set(Some(when));
    }

    pub fn defer(&self) -> Result<Ticket, Error> {
        match self.host(ask!(HostOp::Defer)) {
            HostReply::Ticket(ticket) => Ok(ticket),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("ticket", other),
        }
    }

    pub fn resume(
        &self,
        frame: FrameId,
        ticket: Ticket,
        answer: Result<Vec<u8>, Error>,
    ) -> Result<(), Error> {
        let answer = answer.map_err(crate::kernel::refusal_from);
        match self.host(ask!(HostOp::Resume {
            frame,
            ticket,
            answer,
        })) {
            HostReply::Done => Ok(()),
            HostReply::Refused(refusal) => Err(crate::kernel::error_from(refusal)),
            other => protocol("done", other),
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use abi::Message;

    use super::*;
    use crate::{MessageId, MockHost};

    #[test]
    fn as_committed_reads_what_the_last_block_left_and_not_what_was_written_since() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("forge"));
        ctx.set("a", "landed");
        host.predicting();
        ctx.set("a", "predicted");
        ctx.set("b", "predicted");
        let every = || Range::new("a", None);
        let committed = ctx.as_committed();
        assert_eq!(ctx.get("a").as_deref(), Some(&b"predicted"[..]));
        assert_eq!(ctx.scan(every()).len(), 2);
        assert_eq!(committed.get("a").as_deref(), Some(&b"landed"[..]));
        assert_eq!(committed.scan(every()).len(), 1);
    }

    #[test]
    fn emit_hands_the_host_the_message_and_names_it_in_this_frame() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("forge"));
        let first = ctx.emit_raw("chat", b"a".to_vec(), Reply::None);
        let second = ctx.emit_raw("chat", b"b".to_vec(), Reply::Wanted);
        let third = ctx.emit_raw_as(7, "chat", b"c".to_vec(), Reply::None);
        let id = |seq| MessageId {
            program: "forge".into(),
            seq,
        };
        assert_eq!((first, second, third), (id(0), id(1), id(2)));
        assert_eq!(
            host.take_emissions(),
            [
                Message {
                    target: "chat".into(),
                    payload: b"a".to_vec(),
                    reply: false,
                    acting: None,
                },
                Message {
                    target: "chat".into(),
                    payload: b"b".to_vec(),
                    reply: true,
                    acting: None,
                },
                Message {
                    target: "chat".into(),
                    payload: b"c".to_vec(),
                    reply: false,
                    acting: Some(7),
                },
            ]
        );
    }
}
