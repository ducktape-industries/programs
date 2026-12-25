//! The link_glances contract: what stands now, for whoever reads it, at what each of a program's own
//! duck:// link paths names, in the few words that fit beside its name. The path with nothing in it
//! is the program itself.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "link_glances";

/// The link paths a reader shows, decoded, and the page of their glances it wants.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkGlances {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
pub struct Glance {
    /// Without the name of what they are said of, which stands beside them.
    pub words: String,
    pub mark: GlanceMark,
    /// The accounts the words count, for a reader with room for their faces.
    pub who: Vec<u64>,
}

/// What the words are to whoever reads them; only ever appended to, and one a reader's build has no
/// name for rests.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
)]
#[serde(from = "String", into = "&'static str")]
pub enum GlanceMark {
    /// Said, and asking nothing.
    Rests,
    /// Something goes on there.
    Works,
    /// A person's hand is wanted: the reader's, where the words say so.
    Due,
}

impl From<String> for GlanceMark {
    fn from(name: String) -> GlanceMark {
        match name.as_str() {
            "works" => GlanceMark::Works,
            "due" => GlanceMark::Due,
            _ => GlanceMark::Rests,
        }
    }
}

impl From<GlanceMark> for &'static str {
    fn from(mark: GlanceMark) -> &'static str {
        match mark {
            GlanceMark::Rests => "rests",
            GlanceMark::Works => "works",
            GlanceMark::Due => "due",
        }
    }
}

pub type Glanced = (Vec<String>, Option<Open<Glance>>);

pub type Glances = PageResponse<Glanced>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkGlances,
    mut glance: impl FnMut(&[String]) -> Result<Option<Glance>, Error>,
) -> Result<Glances, Error> {
    crate::labels::each_path(ctx, "link-glances", ask.paths, ask.page, |path| {
        Ok(glance(path)?.map(Open::from))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    #[test]
    fn a_program_says_what_stands_in_it_and_nothing_of_a_path_it_does_not_name() {
        let host = MockHost::default();
        let ask = LinkGlances {
            paths: vec![Vec::new(), vec!["7".to_owned()]],
            page: PageRequest::every(),
        };
        let waits = Glance {
            words: "8 wait on you".to_owned(),
            mark: GlanceMark::Due,
            who: Vec::new(),
        };
        let page = answer(&host.query(MockHost::env("test")), ask, |path| {
            Ok(path.is_empty().then(|| waits.clone()))
        })
        .unwrap();
        assert_eq!(
            page.items,
            [
                (Vec::new(), Some(Open::from(waits))),
                (vec!["7".to_owned()], None),
            ]
        );
    }

    #[test]
    fn a_mark_keeps_its_place_on_the_wire_and_a_later_one_rests() {
        for (tag, mark) in [GlanceMark::Rests, GlanceMark::Works, GlanceMark::Due]
            .into_iter()
            .enumerate()
        {
            assert_eq!(borsh::to_vec(&mark).unwrap(), [tag as u8]);
            assert_eq!(GlanceMark::from(<&str>::from(mark).to_owned()), mark);
        }
        assert_eq!(GlanceMark::from("sings".to_owned()), GlanceMark::Rests);
    }
}
