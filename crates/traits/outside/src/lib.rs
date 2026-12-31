//! The `outside` trait: what stands outside this network and is linked in it, a file at a service, an issue
//! or any web page, as one thing of whichever program fills the role. That program alone says which
//! addresses are the same thing and what it is called. Whoever keeps a link stores the thing's own duck://
//! link in place of the address, and tells what each spot of it links, so that the thing is there for as
//! long as something links it.
pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::BlobId;
use program::within::{ask_of, filled_by, wanted_of};
use program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};
pub use resource_trait::{Address, Part, Resource};

program::within!("outside");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The kind of blob a page's picture is put as.
pub const PICTURE: &str = "web-picture";

/// The part that a link is of a place that keeps its links one by one.
pub const LINK: &str = "link";

/// The first step of the rest of a thing's link, after its program: what stands there is the address, one slash
/// in place of two.
pub const THING: &str = "https:";

/// How many addresses of one spot count, the first of them.
pub const OF_A_SPOT: usize = 20;

/// How many addresses are asked for at once, at the most.
pub const ASKED_AT_ONCE: usize = 100;

/// The picture a web page shows itself with, a JPEG blob, and its size in pixels.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Picture {
    pub blob: BlobId,
    pub width: u32,
    pub height: u32,
}

/// What a web page says of itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Page {
    pub title: String,
    pub about: Option<String>,
    pub picture: Option<Picture>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// From a program: what a spot links outside from now on, all of it, each an address or the thing's
    /// own link. None is what takes the last away. `at` is the place and the parts that lead to the spot in
    /// it, and `by` wrote it there.
    Links {
        at: Address,
        by: AccountNumber,
        links: Vec<String>,
    } = 0,
    /// What the page at a linked address says of itself, as the app of somebody who pasted it read it. An
    /// account says it for itself, with no `by`, and a program for the account whose link it told of.
    Shows {
        address: String,
        page: Open<Page>,
        by: Option<AccountNumber>,
    } = 1,
}

/// How a thing stands at its service.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stands {
    /// In the service's own word, such as `open`. Empty where it has none.
    pub state: String,
    pub over: bool,
    pub due: Option<Due>,
}

/// When a thing is due, as its service says it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Due {
    /// `2027-01-07 18:00`, or `2027-01-07` for a whole day.
    pub clock: String,
    /// The zone that clock is of, such as `UTC`. Empty where the service gives none.
    pub zone: String,
}

/// A thing, for a card of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thing {
    /// The rest of its link.
    pub tail: Vec<String>,
    /// The address that opens it.
    pub opens: String,
    /// The service it is at, such as `Figma`, or its host. It is said by the address alone.
    pub site: String,
    pub title: String,
    pub about: Option<String>,
    pub picture: Option<Picture>,
    pub stands: Option<Stands>,
    /// Whether its service is asked no more how it stands though it is not over, as no place that everyone
    /// reads links it any more. The next link of it has it asked again.
    pub is_left: bool,
    /// Whether nobody has said yet what its page says of itself, and that would be shown.
    pub wants_page: bool,
    /// Who brought it in, and when (ms).
    pub by: AccountNumber,
    pub since: u64,
}

/// The link an address has, or why it can have none, as a sentence.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Tail {
    Is {
        /// The rest of the link.
        tail: Vec<String>,
        /// Whether that stands for an address too long for a link, so that whoever has the link alone has
        /// lost the address.
        is_a_hash: bool,
    } = 0,
    Not {
        why: String,
    } = 1,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// For each address the link of its thing, which it has whether anybody links it or not.
    #[ask(Reply::Tails(Vec<Tail>))]
    Tails { addresses: Vec<String> } = 0,
    /// For each address the thing it is, and none where nothing links that.
    #[ask(Reply::Things(Vec<Option<Open<Thing>>>))]
    Things { addresses: Vec<String> } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Tails(Vec<Tail>) = 0,
    Things(Vec<Option<Open<Thing>>>) = 1,
}

/// What the program that keeps outside things does and answers.
pub trait Outside {
    /// Told by the program that runs now. It refuses nothing of what a spot links: what can be no thing is
    /// left out.
    fn links(
        ctx: &ExecCtx,
        at: Address,
        by: AccountNumber,
        links: Vec<String>,
    ) -> Result<(), Error>;

    fn shows(
        ctx: &ExecCtx,
        address: String,
        page: Open<Page>,
        by: Option<AccountNumber>,
    ) -> Result<(), Error>;

    fn tails(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Tail>, Error>;

    fn things(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<Open<Thing>>>, Error>;
}

pub fn take<O: Outside>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Links { at, by, links } => O::links(ctx, at, by, links),
        Op::Shows { address, page, by } => O::shows(ctx, address, page, by),
    }
}

pub fn answer<O: Outside>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Tails { addresses } => O::tails(ctx, at_once(addresses)?).map(Reply::Tails),
        Query::Things { addresses } => O::things(ctx, at_once(addresses)?).map(Reply::Things),
    }
}

fn at_once(addresses: Vec<String>) -> Result<Vec<String>, Error> {
    match addresses.len() <= ASKED_AT_ONCE {
        true => Ok(addresses),
        false => Err(invalid(format!(
            "{ASKED_AT_ONCE} addresses are answered at once at the most"
        ))),
    }
}

/// Whether this is an address of the web, which a program that keeps links stores as its thing's link.
pub fn is_an_address(link: &str) -> bool {
    link.trim_start().starts_with("https://")
}

/// Whether the network has a program that keeps outside things.
pub fn is_kept(ctx: &QueryCtx) -> bool {
    filled_by::<Op>(ctx).is_some()
}

/// Whether a link leads outside: an address of the web does, and so does the link of the thing one is here.
pub fn leads_outside(ctx: &QueryCtx, link: &str) -> Result<bool, Error> {
    let Some(keeper) = filled_by::<Op>(ctx) else {
        return Ok(false);
    };
    if is_an_address(link) {
        return Ok(true);
    }
    let Ok(link) = ducklink::Link::parse(link.trim()) else {
        return Ok(false);
    };
    let is_of_a_thing = link.tail.first().is_some_and(|first| first == THING);
    let is_here = crosspond_trait::this_chain(ctx).as_ref() == Some(&link.chain);
    match is_of_a_thing & is_here {
        true => ctx.same_program(&link.program, &keeper),
        false => Ok(false),
    }
}

/// Of these links those that lead outside, in their order.
pub fn outside(ctx: &QueryCtx, links: Vec<String>) -> Result<Vec<String>, Error> {
    let mut outside = Vec::new();
    for link in links {
        if leads_outside(ctx, &link)? {
            outside.push(link);
        }
    }
    Ok(outside)
}

/// The duck:// link of the thing at an address, none where nobody fills the role, and refused, saying why,
/// where the address can have none. A place that will not tell of the link has to keep the address in it.
pub fn link_of(ctx: &QueryCtx, address: &str, is_told: bool) -> Result<Option<String>, Error> {
    let (Some(program), Some(here)) = (filled_by::<Op>(ctx), crosspond_trait::this_chain(ctx))
    else {
        return Ok(None);
    };
    let query = Query::Tails {
        addresses: vec![address.to_owned()],
    };
    let mut tails = match ask_of::<Op>(ctx, program.clone(), &query)? {
        Reply::Tails(tails) => tails,
        reply => return Err(unexpected_reply(NAME, "Tails", &reply)),
    };
    let refused = |why: &str| invalid(format!("`{address}` can't be linked: {why}"));
    match tails.pop() {
        Some(Tail::Is {
            is_a_hash: true, ..
        }) if !is_told => Err(refused(
            "it is too long for a link to hold, and only what everyone here reads has it kept beside one. Most services have a shorter address to share",
        )),
        Some(Tail::Is { tail, .. }) => {
            let link = ducklink::Link::new(here, program.as_str(), tail);
            let link = link.map_err(|refused| invalid(refused.sentence))?;
            Ok(Some(link.to_string()))
        }
        Some(Tail::Not { why }) => Err(refused(&why)),
        None => Ok(None),
    }
}

/// What is kept of an address or of a thing's link, none where nothing that everyone reads links it.
pub fn thing_at(ctx: &QueryCtx, address: &str) -> Result<Option<Thing>, Error> {
    let Some(program) = filled_by::<Op>(ctx) else {
        return Ok(None);
    };
    let query = Query::Things {
        addresses: vec![address.to_owned()],
    };
    match ask_of::<Op>(ctx, program, &query)? {
        Reply::Things(mut things) => Ok(things.pop().flatten().and_then(|thing| thing.read())),
        reply => Err(unexpected_reply(NAME, "Things", &reply)),
    }
}

/// The spot that a link is by itself, of a place that keeps its links one by one: however many there are,
/// each counts, and one that goes takes no other with it.
pub fn spot_of(ctx: &QueryCtx, place: Resource, link: &str) -> Address {
    let hash = ctx.sha256(link);
    let id: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    Address::at(place, vec![Part::new(LINK, &id)])
}

/// Tells all that a spot links outside, nothing where that is what takes the last away, and nobody where the
/// role is empty. A refusal comes to the caller's own `reply` and undoes nothing.
pub fn tell(ctx: &ExecCtx, at: Address, by: AccountNumber, links: Vec<String>) {
    if let Some(program) = filled_by::<Op>(ctx) {
        wanted_of(ctx, program, &Op::Links { at, by, links });
    }
}

/// Shows for an account what the page at an address says of itself, which a spot told of links: nobody where
/// the role is empty. A refusal undoes nothing, as one of `tell`.
pub fn show(ctx: &ExecCtx, address: String, page: Page, by: AccountNumber) {
    if let Some(program) = filled_by::<Op>(ctx) {
        let shows = Op::Shows {
            address,
            page: Open::from(page),
            by: Some(by),
        };
        wanted_of(ctx, program, &shows);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
