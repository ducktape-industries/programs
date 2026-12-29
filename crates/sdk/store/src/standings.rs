//! The link_standings contract: how what each of a program's own duck:// link paths names stands
//! now, for a reader that shows the links, a page at a time as link_previews answers their labels.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::preview::Tone;
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "link_standings";

const ASKED: &str = "LinkStandings";

/// The link paths a reader shows, decoded, and the page of their standings it wants.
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
pub struct LinkStandings {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

/// How far the thing has got, and the time (ms) it last moved.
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
pub struct Standing {
    pub stage: Stage,
    pub since: u64,
}

/// How far a thing that gets finished has got; only ever appended to.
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
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Not begun, in its program's word.
    Unstarted { word: String },
    /// Begun and not finished; its program knows of nothing that holds it.
    UnderWay,
    /// Not finished, and held until what it names moves it.
    Waiting { on: On },
    /// Finished, in its program's word and tone.
    Over { word: String, tone: Tone },
}

/// What an unfinished thing is held by; only ever appended to.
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
#[serde(rename_all = "snake_case")]
pub enum On {
    /// This account's next move.
    Account(u64),
    /// What its program says in words.
    Words(String),
    /// The next move of any of these accounts, for a thing held by more than one.
    Accounts(Vec<u64>),
    /// What this duck:// link names, which the link's own program puts in words.
    Link(String),
}

impl Stage {
    pub fn is_over(&self) -> bool {
        matches!(self, Stage::Over { .. })
    }
}

pub type Stood = (Vec<String>, Option<Standing>);

pub type Standings = PageResponse<Stood>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkStandings,
    standing: impl FnMut(&[String]) -> Result<Option<Standing>, Error>,
) -> Result<Standings, Error> {
    crate::labels::each_path(ctx, "link-standings", ask.paths, ask.page, standing)
}

/// How each of a program's own paths stands, asked on chain: none of them where it is not asked.
pub fn asked_each(
    ctx: &QueryCtx,
    program: &str,
    paths: Vec<Vec<String>>,
) -> Result<Vec<Stood>, Error> {
    let said = crate::asked::each::<Standings>(ctx, program, ASKED, paths)?;
    Ok(said.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    #[test]
    fn a_path_that_names_nothing_finishable_stands_as_nothing() {
        let host = MockHost::default();
        let paths = vec![vec!["7".to_owned()], vec!["room".to_owned()]];
        let ask = LinkStandings {
            paths,
            page: PageRequest::every(),
        };
        let under_way = Standing {
            stage: Stage::UnderWay,
            since: 5,
        };
        let page = answer(&host.query(MockHost::env("test")), ask, |path| {
            Ok((path == ["7"]).then(|| under_way.clone()))
        })
        .unwrap();
        assert_eq!(
            page.items,
            [
                (vec!["7".to_owned()], Some(under_way.clone())),
                (vec!["room".to_owned()], None),
            ]
        );
    }

    #[test]
    fn a_stage_keeps_its_place_on_the_wire() {
        let word = String::new;
        let stages = [
            Stage::Unstarted { word: word() },
            Stage::UnderWay,
            Stage::Waiting { on: On::Account(1) },
            Stage::Over {
                word: word(),
                tone: Tone::Good,
            },
        ];
        let tags: Vec<u8> = (stages.iter())
            .map(|stage| borsh::to_vec(stage).unwrap()[0])
            .collect();
        assert_eq!(tags, [0, 1, 2, 3]);
        let held_by = [
            On::Account(1),
            On::Words(word()),
            On::Accounts(vec![1, 2]),
            On::Link(word()),
        ];
        let tags: Vec<u8> = (held_by.iter())
            .map(|on| borsh::to_vec(on).unwrap()[0])
            .collect();
        assert_eq!(tags, [0, 1, 2, 3]);
    }
}
