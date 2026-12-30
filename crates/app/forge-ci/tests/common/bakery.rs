//! A program forge-ci knows only by what every program answers of its own links: news come there, its
//! oven was sold, and nothing ever comes anywhere else.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{BlobId, Error, HashKind, Program, QueryCtx, interface_code};
use store::ends::{Endings, LinkEnds, WaitEnd, answer};

pub const BAKERY: &str = "acme/bakery";
pub const NEWS: &str = "@acme/bakery/news";
pub const OVEN: &str = "@acme/bakery/oven";
pub const CELLAR: &str = "@acme/bakery/cellar";

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asked {
    LinkEnds(LinkEnds),
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Told {
    LinkEnds(Endings),
}

pub struct Bakery;

impl Program for Bakery {
    const NAME: &'static str = BAKERY;
    const TABLES: &'static [program::schema::Table] = &[];
    type Op = ();
    type Query = Asked;
    type Reply = Told;

    fn query(ctx: &QueryCtx, Asked::LinkEnds(ask): Asked) -> Result<Told, Error> {
        let ends = answer(ctx, ask, |path| {
            Ok(match path.first().map(String::as_str) {
                Some("news") => Some(WaitEnd::Comes),
                Some("oven") => Some(WaitEnd::Came {
                    text: "the oven was sold".into(),
                }),
                _ => None,
            })
        })?;
        Ok(Told::LinkEnds(ends))
    }
}

pub fn code() -> Vec<u8> {
    interface_code::<Bakery>()
}

pub fn code_id() -> BlobId {
    program::blob_id(HashKind::Sha256, "program", &code()).unwrap()
}
