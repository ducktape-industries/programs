//! The `model-adapter` trait: one AI provider's own wire. Whoever holds the network's accounts asks a
//! provider's adapter to write each call and to read what comes back, and sends the call itself, so an
//! adapter is shown no key, sends nothing and keeps nothing. It is asked of the program that adapts
//! the provider, on the computer that makes the call.
mod about;
pub mod events;
pub mod fit;
mod input;
pub mod summary;
pub mod tools;
pub mod usage;
mod whole;

pub use abi::role::halo::http::Method;
pub use about::{About, Blank, Entry, KeyAt, KeyPage, Keyed, Plan, Seals, Way};
pub use harness_provider_trait;
pub use model_wire::naming::{self, Naming};
pub use model_wire::{Block, Event, Failure, Model, Offered, Request, SummaryEvent};

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::Class;
use program::within::{Nothing, Sealed, ask_of};
use program::{Error, ProgramId, QueryCtx, unexpected_reply, wrong_state};
use serde::Serialize;
use serde::de::DeserializeOwned;

program::within!("model-adapter", of_an_address);

/// Nothing is done to an adapter: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// A value of the harness wire as its JSON. How that wire grows, and what each side does with a word
/// it was not built for, is `docs/harness-wire.md`'s to say.
pub type Json = Vec<u8>;

/// What is asked of a provider.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Ask {
    /// The next words of a conversation.
    Turn = 0,
    /// A conversation said in fewer words.
    Summary = 1,
    /// One of its models, by name.
    Model {
        name: String,
    } = 2,
    Models = 3,
    /// How much of the account's limits is used.
    Usage = 4,
    /// Which login the account is.
    Login = 5,
}

/// The account a call goes by, as far as an adapter has to know it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Account {
    /// The address it is called at.
    pub base: String,
    /// Whether it is a login, and no key.
    pub signed_in: bool,
}

/// `request` is the `Request` of a turn or a summary, and empty for any other ask. What another
/// provider or another account sealed in its conversation is already out of it or in plain words, and
/// each picture it named stands in it whole.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Writing {
    pub ask: Ask,
    pub account: Account,
    pub request: Json,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Written {
    Call(Call) = 0,
    /// The answer, as the provider need not be asked.
    Known(Told) = 1,
    /// A `Failure`: it can't be asked so.
    Failed(Json) = 2,
}

/// A call to the provider. The account's key or login is put in it as it is sent. It is refused where a
/// header here has the name of the one that holds it, names the server (`host`), or says how the answer
/// is packed (`accept-encoding`) or where the request ends (`content-length`, `connection` and the like).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    pub method: Method,
    pub path: Path,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Whether an answer of status 200 is read as it comes (`Hear`), and not whole (`Read`).
    pub streams: bool,
}

/// Where on the account's own server a call goes. There is no way to name another.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Path {
    /// Under the account's base, like `/v1/messages`.
    OfBase(String) = 0,
    /// From the root of its server.
    OfServer(String) = 1,
}

/// What has come of an answer that is read as it comes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Piece {
    pub ask: Ask,
    pub model: String,
    /// What the adapter answered to the piece before, and empty with the first.
    pub state: Vec<u8>,
    /// What came since, a line or more at a time, and with the last what no line ended. A provider
    /// says each thing in a line or a few, and one line can hold a whole picture.
    pub bytes: Vec<u8>,
    /// Whether nothing comes after.
    pub last: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Heard {
    pub state: Vec<u8>,
    /// Each an `Event` of a turn, or the one `SummaryEvent` of a summary. By the last piece the answer
    /// has ended in a reply, a summary or a failure.
    pub said: Vec<Json>,
}

/// An answer read whole: one that does not stream, or a refusal.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answer {
    pub ask: Ask,
    pub account: Account,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Now, in milliseconds since 1970.
    pub now: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Told {
    /// A `Model`.
    Model(Json) = 0,
    /// Each an `Offered`, as the provider orders them.
    Models(Vec<Json>) = 1,
    Usage(Vec<Window>) = 2,
    /// The email the provider names the login by.
    Login(String) = 3,
    /// A `Failure`.
    Failed(Json) = 4,
    /// The account itself is refused, whatever it asks, and why.
    Refused(String) = 5,
}

/// One of an account's limits. One that covers all it asks is named by its length (`five_hour`,
/// `seven_day`, `90_minutes`), one that covers a part by its length and the part (`seven_day_opus`),
/// any other as its provider names it (`usage` spells the first).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Window {
    pub name: String,
    /// In millionths of the limit.
    pub used: u64,
    /// When it is empty again, in milliseconds since 1970, and 0 where nothing says.
    pub reset: u64,
}

/// What a block its provider sealed or cited is to anyone else.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Plain {
    /// None where it says nothing without its seal.
    pub words: Option<String>,
    /// The use of a server's tool that it is the result of, by its id.
    pub answers: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    About = 0,
    Write(Writing) = 1,
    Hear(Piece) = 2,
    Read(Answer) = 3,
    /// The limits an answer's own headers tell of, whatever it answers.
    Limits {
        headers: Vec<(String, String)>,
    } = 4,
    /// Each a `Block` the provider wrote.
    Plain {
        blocks: Vec<Json>,
    } = 5,
    /// The model a turn that draws goes to, of those it offers, each an `Offered`.
    Draws {
        offered: Vec<Json>,
        asked: Option<String>,
    } = 6,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    About(Open<About>) = 0,
    Written(Written) = 1,
    Heard(Heard) = 2,
    Read(Told) = 3,
    Limits(Vec<Window>) = 4,
    Plain(Vec<Plain>) = 5,
    Draws(Result<String, String>) = 6,
}

/// What is said of an ask before it is sent.
pub enum Said {
    Call(Call),
    Known(Told),
}

/// An adapter. None of its functions is handed anything to read or keep by, since each answers from
/// what it is asked alone.
pub trait Adapter: Sized {
    /// The adapter that a program of this name is: one code may adapt several providers, each as a program
    /// of its own. None: it adapts none by that name.
    fn under(program: &str) -> Option<Self>;

    fn about(&self) -> About;

    fn write(&self, ask: Ask, account: Account, request: Request) -> Result<Said, Failure>;

    fn hear(&self, piece: Piece) -> Heard;

    fn read(&self, answer: Answer) -> Told;

    fn limits(&self, _headers: Vec<(String, String)>) -> Vec<Window> {
        Vec::new()
    }

    /// By default a text without its citations, and nothing of any other block.
    fn plain(&self, block: &Block) -> Plain {
        let words = match block {
            Block::Text { text, .. } => Some(text.clone()),
            _ => None,
        };
        Plain {
            words,
            answers: None,
        }
    }

    fn draws(&self, _offered: Vec<Offered>, _asked: Option<String>) -> Result<String, String> {
        Err(format!("{} draws no pictures", self.about().name))
    }
}

pub fn take<T: Adapter>(_ctx: &program::Ctx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<T: Adapter>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let env = ctx.env();
    let program = env.program.as_str();
    let adapter = T::under(program).ok_or_else(|| {
        wrong_state(format!(
            "{program} is the name of no provider this code calls"
        ))
    })?;
    Ok(match query {
        Query::About => Reply::About(Open::of(&adapter.about())),
        Query::Write(writing) => Reply::Written(written(&adapter, writing)),
        Query::Hear(piece) => Reply::Heard(adapter.hear(piece)),
        Query::Read(answer) => Reply::Read(adapter.read(answer)),
        Query::Limits { headers } => Reply::Limits(adapter.limits(headers)),
        Query::Plain { blocks } => {
            let blocks = blocks
                .iter()
                .map(|block| read_json::<Block>("Block", block));
            let plain = blocks.map(|block| block.map(|block| adapter.plain(&block)));
            Reply::Plain(plain.collect::<Result<_, _>>()?)
        }
        Query::Draws { offered, asked } => {
            let offered = offered.iter().map(|model| read_json("Offered", model));
            Reply::Draws(adapter.draws(offered.collect::<Result<_, _>>()?, asked))
        }
    })
}

fn written<T: Adapter>(adapter: &T, writing: Writing) -> Written {
    let Writing {
        ask,
        account,
        request,
    } = writing;
    let request = match ask {
        Ask::Turn | Ask::Summary => serde_json::from_slice(&request).map_err(|error| {
            Failure::new(Class::Wire, format!("the request does not read: {error}"))
        }),
        Ask::Model { .. } | Ask::Models | Ask::Usage | Ask::Login => Ok(Request::default()),
    };
    match request.and_then(|request| adapter.write(ask, account, request)) {
        Ok(Said::Call(call)) => Written::Call(call),
        Ok(Said::Known(told)) => Written::Known(told),
        Err(failure) => Written::Failed(json(&failure)),
    }
}

/// The value of the header of that name, in whichever letters it was sent.
pub fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let found = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name));
    found.map(|(_, value)| value.trim())
}

/// A failure as what was asked for is told of it.
pub fn failed(failure: &Failure) -> Told {
    Told::Failed(json(failure))
}

pub fn json<T: Serialize>(value: &T) -> Json {
    serde_json::to_vec(value).expect("a value of the harness wire is JSON")
}

pub fn read_json<T: DeserializeOwned>(shape: &str, bytes: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(bytes).map_err(|error| {
        program::invalid(format!("this is no {shape} of the harness wire: {error}"))
    })
}

/// The bytes that ask an adapter, for whoever runs its code beside itself (`QUERY_HERE`).
pub fn asked(query: &Query) -> Vec<u8> {
    Sealed::of::<Op>(query).bytes()
}

pub fn about(ctx: &QueryCtx, adapter: ProgramId) -> Result<Option<About>, Error> {
    match ask_of::<Op>(ctx, adapter, &Query::About)? {
        Reply::About(about) => Ok(about.read()),
        other => Err(unexpected_reply(NAME, "About", &other)),
    }
}

pub fn draws(
    ctx: &QueryCtx,
    adapter: ProgramId,
    offered: Vec<Json>,
    asked: Option<String>,
) -> Result<Result<String, String>, Error> {
    match ask_of::<Op>(ctx, adapter, &Query::Draws { offered, asked })? {
        Reply::Draws(model) => Ok(model),
        other => Err(unexpected_reply(NAME, "Draws", &other)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
