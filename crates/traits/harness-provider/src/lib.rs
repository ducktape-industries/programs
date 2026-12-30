//! The `harness-provider` trait: what a program does that takes the turns of agents. An agent's settings
//! name one, or a program that says through which one it works, as an adapter does. A word that the program
//! in the role knows, such as `anthropic`, is an older name for such an adapter, and as good. Whoever asks
//! for a turn learns here which program takes it and what one request of it is, and asks that one. The
//! words between the two are theirs, carried here as an HTTP request.
use std::future::Future;

use abi::BlobId;
use abi::open::{Later, Open};
use abi::role::halo::http::Head;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use model_wire::naming::Naming;
pub use pending_trait::Delivery;
use program::awaiting::Root;
use program::within::{ByTrait, ask_of, filler};
use program::{AccountNumber, Ctx, Error, ProgramId, QueryCtx, code, unexpected_reply};
use store::{PageRequest, PageRows};

program::within!("harness-provider");

/// This trait as whoever calls a program that implements it names it.
pub type Asked = ByTrait<Op>;

/// What a provider does beside answering in words, which not each of its accounts can.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Capability {
    Image,
}

impl Capability {
    pub const ALL: &[Self] = &[Self::Image];
}

/// One question. Where nobody can take it now but somebody will, it waits, and it is answered with an
/// HTTP response.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Request {
    /// As the agent's settings name it, an adapter's own name too.
    pub provider: String,
    /// The asker's own name for the conversation, which its body carries too. None: it belongs to none.
    pub talk: Option<String>,
    pub needs: Option<Capability>,
    pub head: Head,
    /// Parts joined in order.
    pub body: Vec<BlobId>,
    pub delivery: Delivery,
}

/// Whether a provider answers now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answering {
    /// At once, and by this many: another takes over where one fails.
    Now(u64) = 0,
    /// A request waits until one can take it.
    Later = 1,
    /// A request waits until somebody does what these words say, shown as they are.
    Held(String) = 2,
    /// The program knows no such provider.
    Never = 3,
    /// A request is refused until somebody does what these words say, shown as they are.
    Refused(String) = 4,
}

/// What one request of a provider is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Turns {
    /// One reply to the whole conversation. Its calls are the asker's to run, and the asker asks again
    /// with their results.
    Replies = 0,
    /// All that is done until the turn is over, by whoever keeps the conversation itself. It is sent
    /// only what is new, and is never sent the same turn twice, since its work may be half done. A
    /// call it makes of the asker's tools stands in the answer while that still forms, and it goes on
    /// once `Op::Returned` brings the result, or without that where `Op::UnderWay` says so.
    /// `knows_the_talk` is whether it still has what was said before in the talk asked of; where it has
    /// not, it is told all of it.
    Whole { knows_the_talk: bool } = 1,
}

/// What came of a call that an answer still forming made of its asker's tools.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Returned {
    /// The request's own.
    pub delivery: Delivery,
    pub call: String,
    /// The result in the words the request's body is written in, in parts joined in order.
    pub result: Vec<BlobId>,
}

/// Calls that an answer still forming made of its asker's tools and is to go on without.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnderWay {
    /// The request's own.
    pub delivery: Delivery,
    /// One whose result is there already is passed over.
    pub calls: Vec<String>,
}

/// What whoever asks a provider has to know of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Provider {
    /// The word that prices and usage go by, the same whether the settings say it or name an adapter for
    /// it. For what no price list knows, the adapter's own name.
    pub word: String,
    /// How long, in milliseconds, it holds a conversation it was sent, so that sending it again costs
    /// less. None: as long as nobody knows.
    pub remembers: Option<u64>,
    /// What people call it.
    pub name: Later<Option<String>>,
    /// How its models' ids tell which of a family is the newest. None: they are shown by the names it
    /// gives them.
    pub naming: Later<Option<Naming>>,
    /// The program that adapts it, by whose name the settings of a new agent name it. None: they name it as
    /// it was asked after.
    pub adapter: Later<Option<ProgramId>>,
    /// The plans of a person's own that the asker's answers use up, one for each computer that may answer.
    pub plans: Later<Vec<Open<Plan>>>,
    /// The files beside images that its models read whole. None: it doesn't say, and is shown PDFs alone.
    pub reads: Later<Option<Open<Reads>>>,
}

/// The files a provider's models read whole, such as a film or a sound, each as it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reads {
    /// Their media types: that of a PDF, and of a film or a sound as `model_wire::playing` has them.
    pub media: Vec<String>,
    /// The most bytes that the files of one answer may have together, images and PDFs among them.
    pub most: u64,
    /// What a model is told beside the tool that shows it one, such as where the file then lies for it.
    pub how: Option<String>,
}

impl Reads {
    pub fn reads(&self, media: &str) -> bool {
        self.media.iter().any(|read| read == media)
    }

    pub fn hears(&self) -> bool {
        self.media.iter().any(|read| read.starts_with("audio/"))
    }
}

/// A plan that a person has with a product, whose own command answers for them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Plan {
    pub owner: AccountNumber,
    /// What people call the product.
    pub name: String,
    pub left: Left,
}

/// How much of a plan is used, as far as anybody here knows. Times are in ms.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Left {
    /// The product doesn't say.
    Unsaid = 0,
    /// No answer has ended yet that it could have been read after.
    NotYet = 1,
    /// It could not be read then, nor before.
    Unread { at: u64 } = 2,
    /// As it was read then. `used_since`: more was answered after that, and nothing was read since.
    Read {
        at: u64,
        used_since: bool,
        limits: Vec<Open<Limit>>,
    } = 3,
}

/// One limit of a plan.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Limit {
    /// What the product calls it.
    pub name: Option<String>,
    /// The part of the plan it holds for, as the product calls that. None: all of it.
    pub part: Option<String>,
    /// How long it runs. None: the product named no length.
    pub lasts: Option<Lasts>,
    /// How much of it is used, in millionths, and more than all of it where the product says so.
    pub used: u32,
    /// When it is full again, in ms. None: the product named no time.
    pub resets: Option<u64>,
}

/// A month of the calendar has no fixed number of minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Lasts {
    Minutes(u64) = 0,
    Months(u32) = 1,
}

/// Where an answer is heard as it forms: a lane, the node that says it there, and what to ask of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Feed {
    pub lane: String,
    pub node: Vec<u8>,
    pub ask: Vec<u8>,
}

/// Why a provider answers nobody now, and what would end that. A link to the screen that ends it is its
/// path under the program that says this.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Standstill {
    pub provider: String,
    pub provider_name: String,
    /// Where an account of it is added.
    pub adds_at: Vec<String>,
    pub limited: Option<LimitReached>,
    /// The accounts out of use, each until somebody acts.
    pub out: Vec<OutOfUse>,
}

/// An account takes no more until its limit resets, at a time in ms where that is known.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LimitReached {
    pub until: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OutOfUse {
    pub owner: AccountNumber,
    pub back_by: BackBy,
    /// Whether it is still good, and only no computer runs it.
    pub is_only_down: bool,
    /// Where its owner puts it back in use.
    pub mended_at: Vec<String>,
}

/// What its owner gives again to put an account back in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum BackBy {
    /// Nothing: it needs neither.
    Nothing = 0,
    Key = 1,
    SignIn = 2,
}

/// An account the network holds of a provider, by the provider's word, and whose it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Account {
    pub provider: String,
    pub owner: AccountNumber,
}

/// A request nobody answered yet: its number, the node it was given to, none while nobody takes it, and
/// the block it has stood so since. `waits_for`: while nobody takes it, the one node that alone may, none
/// where several may or nobody can.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenRequest {
    pub number: u64,
    pub node: Option<Vec<u8>>,
    pub since: u64,
    pub waits_for: Later<Option<Vec<u8>>>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Request(crate::Request) = 0,
    /// Taken as long as the turn goes on. Its asker brings one that came too late with the next request.
    Returned(crate::Returned) = 1,
    /// The turn goes on without each of these calls whose result is not there soon. `Returned` still brings
    /// it. An agent that has nothing left to say before that is not done: its turn stays open until it is
    /// told every such result, or its asker has had enough (the `asker` trait's `Enough`).
    UnderWay(crate::UnderWay) = 2,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Which program takes the turns of agents whose settings name this one.
    #[ask(Reply::Through(Option<ProgramId>))]
    Through = 0,
    /// `asker` is the agent a request would be sent as, since some agents may be answered and others not,
    /// and `talk` what the request would carry, since a conversation may go on where none begins. None:
    /// it is asked of no agent, or of no conversation of theirs.
    #[ask(Reply::Answering(crate::Answering))]
    Answering {
        provider: String,
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
        talk: Option<String>,
    } = 1,
    /// `talk` is the asker's own name for the conversation, the one its requests carry.
    #[ask(Reply::Turns(crate::Turns))]
    Turns {
        provider: String,
        agent: AccountNumber,
        talk: String,
    } = 2,
    /// Which of the asking program's requests, delivered so, are open and nobody has yet.
    #[ask(Reply::Waiting(Vec<Delivery>))]
    Waiting { deliveries: Vec<Delivery> } = 3,
    /// Where the asking program's request, delivered so, is heard as its answer forms.
    #[ask(Reply::Feed(Option<crate::Feed>))]
    Feed { delivery: Delivery } = 4,
    /// `Of` with no asker, by its older name.
    #[ask(Reply::Provider(Option<Open<crate::Provider>>))]
    Provider { provider: String } = 5,
    /// The provider to ask for what is needed, where nobody named one. `asker` is the account the
    /// request will be sent as, since an account may lie on a computer that takes only some calls.
    #[ask(Reply::Choice(Option<String>))]
    Choice {
        needs: Option<Capability>,
        asker: Option<AccountNumber>,
    } = 6,
    /// The model a turn that draws goes to, of those a provider offers, each as the JSON its list of
    /// models holds.
    #[ask(Reply::Draws(Result<String, String>))]
    Draws {
        provider: String,
        offered: Vec<Vec<u8>>,
        asked: Option<String>,
    } = 7,
    /// Why a provider answers nobody, or none where it does or will.
    #[ask(Reply::Standstill(Option<Open<crate::Standstill>>))]
    Standstill { provider: String } = 8,
    /// How many of a provider's accounts may be given a request now: 0 where none is ready. Where each is
    /// at its limit, the one whose limit ends first may.
    #[ask(Reply::Ready(u64))]
    Ready { provider: String } = 9,
    /// The accounts the network holds, by provider.
    #[ask(Reply::Accounts(PageRows<Open<Account>>))]
    Accounts { page: PageRequest } = 10,
    /// What a program asked, delivered so, that nobody answered yet.
    #[ask(Reply::OpenRequests(PageRows<Open<OpenRequest>>))]
    OpenRequests {
        asker: ProgramId,
        delivery: Delivery,
        page: PageRequest,
    } = 11,
    /// What is to be known of a provider. `asker` is the agent whose plans it names, and with none it names
    /// no plan.
    #[ask(Reply::Provider(Option<Open<crate::Provider>>))]
    Of {
        provider: String,
        asker: Option<AccountNumber>,
    } = 12,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    /// None: the program itself.
    Through(Option<ProgramId>) = 0,
    Answering(Answering) = 1,
    Turns(Turns) = 2,
    /// Those of the requests asked about that wait, each named as it was asked.
    Waiting(Vec<Delivery>) = 3,
    Feed(Option<Feed>) = 4,
    /// None: the program knows no such provider.
    Provider(Option<Open<Provider>>) = 5,
    Choice(Option<String>) = 6,
    /// The model's name, or why it draws with none.
    Draws(Result<String, String>) = 7,
    Standstill(Option<Open<Standstill>>) = 8,
    Ready(u64) = 9,
    Accounts(PageRows<Open<Account>>) = 10,
    OpenRequests(PageRows<Open<OpenRequest>>) = 11,
}

/// Turned down by a program that takes no turns itself.
fn takes_no_turns() -> Error {
    Error::new(
        code::UNSUPPORTED,
        "this program takes no turns itself: Through names the one that does",
    )
}

/// A program whose name an agent's settings give as the provider. An adapter says by `through` which program
/// takes the turns, and nothing else. A program that takes them says all but `through`.
pub trait HarnessProvider {
    fn through(_ctx: &QueryCtx) -> Result<Option<ProgramId>, Error> {
        Ok(None)
    }

    fn request(_ctx: &Ctx, _request: Request) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(Err(takes_no_turns()))
    }

    /// What came of a call of the open request `returned.delivery` names, from the program that asked it.
    fn returned(
        _ctx: &Ctx,
        _returned: Returned,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(Err(takes_no_turns()))
    }

    /// Calls of the open request `under_way.delivery` names that its turn need not wait for, from the
    /// program that asked it.
    fn under_way(
        _ctx: &Ctx,
        _under_way: UnderWay,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(Err(takes_no_turns()))
    }

    fn answering(
        _ctx: &QueryCtx,
        _provider: String,
        _needs: Option<Capability>,
        _asker: Option<AccountNumber>,
        _talk: Option<String>,
    ) -> Result<Answering, Error> {
        Err(takes_no_turns())
    }

    fn turns(
        _ctx: &QueryCtx,
        _provider: String,
        _agent: AccountNumber,
        _talk: String,
    ) -> Result<Turns, Error> {
        Err(takes_no_turns())
    }

    fn waiting(
        _ctx: &QueryCtx,
        _asker: ProgramId,
        _deliveries: Vec<Delivery>,
    ) -> Result<Vec<Delivery>, Error> {
        Err(takes_no_turns())
    }

    /// None where nobody may hear it, or nothing says it as it forms.
    fn feed(
        _ctx: &QueryCtx,
        _asker: ProgramId,
        _delivery: Delivery,
    ) -> Result<Option<Feed>, Error> {
        Err(takes_no_turns())
    }

    fn of(
        _ctx: &QueryCtx,
        _provider: String,
        _asker: Option<AccountNumber>,
    ) -> Result<Option<Provider>, Error> {
        Err(takes_no_turns())
    }

    /// One that answers `asker` now, else one that will, else one that says why it doesn't. None where
    /// no provider here does what is needed for them.
    fn choice(
        _ctx: &QueryCtx,
        _needs: Option<Capability>,
        _asker: Option<AccountNumber>,
    ) -> Result<Option<String>, Error> {
        Err(takes_no_turns())
    }

    fn draws(
        _ctx: &QueryCtx,
        _provider: String,
        _offered: Vec<Vec<u8>>,
        _asked: Option<String>,
    ) -> Result<Result<String, String>, Error> {
        Err(takes_no_turns())
    }

    fn standstill(_ctx: &QueryCtx, _provider: String) -> Result<Option<Standstill>, Error> {
        Err(takes_no_turns())
    }

    fn ready(_ctx: &QueryCtx, _provider: String) -> Result<u64, Error> {
        Err(takes_no_turns())
    }

    fn accounts(_ctx: &QueryCtx, _page: PageRequest) -> Result<PageRows<Open<Account>>, Error> {
        Err(takes_no_turns())
    }

    fn open_requests(
        _ctx: &QueryCtx,
        _asker: ProgramId,
        _delivery: Delivery,
        _page: PageRequest,
    ) -> Result<PageRows<Open<OpenRequest>>, Error> {
        Err(takes_no_turns())
    }
}

pub fn take<T: HarnessProvider>(ctx: &Ctx, op: Op) -> Root {
    match op {
        Op::Request(request) => Box::pin(T::request(ctx, request)),
        Op::Returned(returned) => Box::pin(T::returned(ctx, returned)),
        Op::UnderWay(under_way) => Box::pin(T::under_way(ctx, under_way)),
    }
}

pub fn answer<T: HarnessProvider>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Through => T::through(ctx).map(Reply::Through),
        Query::Answering {
            provider,
            needs,
            asker,
            talk,
        } => T::answering(ctx, provider, needs, asker, talk).map(Reply::Answering),
        Query::Turns {
            provider,
            agent,
            talk,
        } => T::turns(ctx, provider, agent, talk).map(Reply::Turns),
        Query::Waiting { deliveries } => {
            let asker = ctx.env().sending_program()?.clone();
            T::waiting(ctx, asker, deliveries).map(Reply::Waiting)
        }
        Query::Feed { delivery } => {
            let asker = ctx.env().sending_program()?;
            T::feed(ctx, asker, delivery).map(Reply::Feed)
        }
        Query::Provider { provider } => known::<T>(ctx, provider, None),
        Query::Of { provider, asker } => known::<T>(ctx, provider, asker),
        Query::Choice { needs, asker } => T::choice(ctx, needs, asker).map(Reply::Choice),
        Query::Draws {
            provider,
            offered,
            asked,
        } => T::draws(ctx, provider, offered, asked).map(Reply::Draws),
        Query::Standstill { provider } => {
            let standstill = T::standstill(ctx, provider)?;
            Ok(Reply::Standstill(standstill.as_ref().map(Open::of)))
        }
        Query::Ready { provider } => T::ready(ctx, provider).map(Reply::Ready),
        Query::Accounts { page } => T::accounts(ctx, page).map(Reply::Accounts),
        Query::OpenRequests {
            asker,
            delivery,
            page,
        } => T::open_requests(ctx, asker, delivery, page).map(Reply::OpenRequests),
    }
}

fn known<T: HarnessProvider>(
    ctx: &QueryCtx,
    provider: String,
    asker: Option<AccountNumber>,
) -> Result<Reply, Error> {
    let provider = T::of(ctx, provider, asker)?;
    Ok(Reply::Provider(provider.as_ref().map(Open::of)))
}

/// The program that takes the turns of agents whose settings name `program`.
pub fn through(ctx: &QueryCtx, program: ProgramId) -> Result<ProgramId, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::Through)? {
        Reply::Through(through) => Ok(through.unwrap_or(program)),
        other => Err(unexpected_reply(&program, "Through", &other)),
    }
}

/// The program that answers a provider that is no program.
pub fn in_the_role(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    filler::<Op>(ctx)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
