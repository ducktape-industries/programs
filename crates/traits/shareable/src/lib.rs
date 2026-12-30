//! The `shareable` trait: what a program implements so that one of the things it keeps can be shown by
//! a link to somebody with no account. Identity keeps the link's key and which thing it is for
//! (`AddEphemeralKey`), whoever holds the link signs these queries with it, and this crate finds the
//! thing by that key before the program is asked, and answers none where a read list keeps strangers
//! from the program. A program that implements none shows nothing outside.
//! What a client of such a link sends and reads: README.
pub use abi::AccountNumber;
use abi::open::Open;
use access_contract::Reader;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use identity_contract::Rights;
use identity_contract::{Reading, ReadingAccount as _};
use program::within::call_of;
use program::{Error, ExecCtx, ProgramId, QueryCtx, not_found, unauthorized};

program::within!("shareable", of_an_address, for_anyone);

/// How many bytes of a thing's words one answer carries before the rest is left to the next.
pub const PART: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// From identity alone, as it takes a key for the thing: refused where the program shows nobody
    /// outside such a thing, lets nobody outside do with it what `rights` says, or where `by`, none
    /// for the validators' vote, may not open it. The key goes with the refusal.
    Opening {
        kind: String,
        id: String,
        rights: Rights,
        by: Option<AccountNumber>,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What the key this is signed by lets whoever holds it read, as it is now, or none: from its
    /// start, or on from where the part before said the rest begins.
    Shown { after: Option<Vec<u8>> } = 0,
    /// The bytes from `offset` on of a file that `Shown` names now, or none.
    File { file: String, offset: u64 } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Shown(Option<Open<Shown>>) = 0,
    File(Option<Open<Part>>) = 1,
}

/// One thing as somebody outside reads it. It names no account, no address of this network and no
/// folder: people stand in it by their names, and files by the ids in `files`.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shown {
    pub title: String,
    /// The name of whoever made it.
    pub by: Option<String>,
    /// Markdown. A picture in it is `![words](id)`, the id being one of `files`.
    pub text: String,
    pub files: Vec<Open<File>>,
    /// Where the rest begins, for a thing whose words one answer does not carry. The parts read as
    /// one text with an empty line between each two.
    pub next: Option<Vec<u8>>,
}

impl Shown {
    pub fn text(title: impl Into<String>, text: impl Into<String>) -> Shown {
        Shown {
            title: title.into(),
            text: text.into(),
            ..Shown::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct File {
    pub id: String,
    pub name: String,
    /// Its media type, `application/octet-stream` where the program can't tell.
    pub media: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Part {
    /// What names these contents and no others: where it is another than the part before said, the
    /// file changed on the way and is read from its start again.
    pub of: Vec<u8>,
    pub bytes: Vec<u8>,
    pub ends: bool,
}

/// What a program answers of its things. `kind` and `id` name one as the program's own addresses do,
/// and a spelling it would not write itself names nothing.
pub trait Shareable {
    /// Whether there is such a thing that people with no account may be shown, and `who`, none for
    /// the validators' vote, may show it to them: what `shown` answers, for as long as the key stands.
    fn may_open(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        who: Option<AccountNumber>,
    ) -> Result<bool, Error>;

    /// None for a thing that is not there, and for one that nobody outside may be shown now,
    /// whoever opened it. `after` is what the part before gave as `next`.
    fn shown(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        after: Option<&[u8]>,
    ) -> Result<Option<Shown>, Error>;

    fn file(
        _ctx: &QueryCtx,
        _kind: &str,
        _id: &str,
        _file: &str,
        _offset: u64,
    ) -> Result<Option<Part>, Error> {
        Ok(None)
    }
}

pub fn take<S: Shareable>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let Op::Opening {
        kind,
        id,
        rights,
        by,
    } = op;
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    if !ctx.sent_by_program(&identity)? {
        return Err(unauthorized(
            "identity alone tells this, as it takes a key for the thing: send it AddEphemeralKey",
        ));
    }
    if rights != Rights::Read {
        return Err(unauthorized(format!(
            "{} lets somebody with no account read a thing and do nothing else with it",
            ctx.env().program
        )));
    }
    if S::may_open(ctx, &kind, &id, by)? {
        return Ok(());
    }
    let is_there = S::may_open(ctx, &kind, &id, None)?;
    Err(match by.filter(|_| is_there) {
        Some(who) => unauthorized(format!(
            "account {who} may not show the {kind} {id} to people with no account"
        )),
        None => not_found(format!(
            "{} shows nobody outside a {kind} {id}: there is none, or none that everybody here reads",
            ctx.env().program
        )),
    })
}

pub fn answer<S: Shareable>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Shown { after } => Reply::Shown(match read_by_its_key(ctx)? {
            Some((kind, id)) => {
                S::shown(ctx, &kind, &id, after.as_deref())?.map(|shown| Open::of(&shown))
            }
            None => None,
        }),
        Query::File { file, offset } => Reply::File(match read_by_its_key(ctx)? {
            Some((kind, id)) => {
                S::file(ctx, &kind, &id, &file, offset)?.map(|part| Open::of(&part))
            }
            None => None,
        }),
    })
}

/// The kind and the id of what the key this query is signed by lets whoever holds it read here.
fn read_by_its_key(ctx: &QueryCtx) -> Result<Option<(String, String)>, Error> {
    let Reading::Ephemeral(held) = ctx.reading()? else {
        return Ok(None);
    };
    let stranger = Reader::Key(held.key);
    let is_kept_out = access_contract::kept_from(ctx, stranger, &ctx.env().program)?;
    let reads = held.rights == Rights::Read && !is_kept_out;
    Ok(reads.then_some((held.place.kind, held.place.id)))
}

/// Whether a read list keeps whoever holds the link this query is signed by from `program`: asked
/// before a thing shows what another program keeps, as a page does a picture from files, since no list
/// keeps a program that asks for somebody else.
pub fn is_kept_from(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    match ctx.reading()? {
        Reading::Ephemeral(held) => access_contract::kept_from(ctx, Reader::Key(held.key), program),
        Reading::Chain | Reading::Account(_) => Ok(true),
    }
}

/// Tells the program that keeps a thing that a key is being taken for it, whose refusal undoes the
/// frame.
pub fn opening(
    ctx: &ExecCtx,
    program: ProgramId,
    kind: String,
    id: String,
    rights: Rights,
    by: Option<AccountNumber>,
) {
    let opening = Op::Opening {
        kind,
        id,
        rights,
        by,
    };
    call_of(ctx, program, &opening);
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
