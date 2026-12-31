//! The link_sizes contract: what kind of work is left in what each of a program's own duck:// link
//! paths names, for a reader that gives the work to somebody by it, a page at a time as link_previews
//! answers their labels.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse};

const ASKED: &str = "LinkSizes";

/// The link paths a reader asks of, decoded, and the page of their sizes it wants.
#[derive(
    Clone,
    Debug,
    Default,
    PartialEq,
    PartialOrd,
    Ord,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct LinkSizes {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

/// What kind of work is left (design, building, landing), never how many lines it takes; only ever appended to.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    /// The cause and the right result are known, or only checking, landing, telling and waiting are left.
    Small,
    /// One change whose design is settled or plain.
    Middle,
    /// The design itself is open, or it reaches over several parts.
    Large,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Middle, Size::Large];

    pub fn word(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Middle => "middle",
            Size::Large => "large",
        }
    }
}

pub type Sizes = PageResponse<(Vec<String>, Option<Size>)>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkSizes,
    size: impl FnMut(&[String]) -> Result<Option<Size>, Error>,
) -> Result<Sizes, Error> {
    crate::labels::each_path(ctx, "link-sizes", ask.paths, ask.page, size)
}

pub fn asked(ctx: &QueryCtx, program: &str, path: Vec<String>) -> Result<Option<Size>, Error> {
    Ok(crate::asked::one(ctx, program, ASKED, path)?.flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    #[test]
    fn each_path_is_answered_its_size_or_none() {
        let host = MockHost::default();
        let paths = vec![vec!["7".to_owned()], vec!["room".to_owned()]];
        let ask = LinkSizes {
            paths: paths.clone(),
            page: PageRequest::every(),
        };
        let said = answer(&host.query(MockHost::env("test")), ask, |path| {
            Ok((path == ["7"]).then_some(Size::Middle))
        });
        let [seven, room] = <[_; 2]>::try_from(paths).unwrap();
        assert_eq!(
            said.unwrap().items,
            [(seven, Some(Size::Middle)), (room, None)]
        );
    }

    #[test]
    fn a_size_keeps_its_place_and_its_word() {
        let tags = Size::ALL.map(|size| abi::encode(&size)[0]);
        assert_eq!(tags, [0, 1, 2]);
        assert_eq!(Size::ALL.map(Size::word), ["small", "middle", "large"]);
    }
}
