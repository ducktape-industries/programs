//! The link_progress contract: how far along what each of a program's own duck:// link paths names
//! is, for a reader that shows it outside the program's own view and keeps it moving there. The
//! program announces at the thing's address what changes its answer.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::preview::Tone;
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::{PageRequest, PageResponse};

pub const QUERY: &str = "link_progress";

const CUT: &str = "…";

/// The link paths a reader shows, decoded, and the page of their progress it wants.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LinkProgress {
    pub paths: Vec<Vec<String>>,
    pub page: PageRequest,
}

/// A thing that moves and gets finished, as a reader shows it.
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
pub struct Progress {
    pub title: String,
    /// The account that does it.
    pub who: Option<u64>,
    /// What is said of it now, blank where nothing is: the plain words a person reads, since where it
    /// is shown nothing styles or presses them.
    pub line: String,
    pub stages: Vec<StageMark>,
    /// The stage under way, counted from 0: as many as there are stages once all are behind it.
    pub at: u32,
    /// The time (ms) it runs since, for a thing told by how long it has run: the stage under way
    /// gives it its icon and colour.
    pub running: Option<u64>,
    pub over: Option<Over>,
}

/// One stage of the way, as whoever does the work named it.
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
pub struct StageMark {
    pub name: String,
    /// One emoji.
    pub icon: Option<String>,
    /// Red, green and blue.
    pub color: Option<[u8; 3]>,
}

/// How a thing ended.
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
pub struct Over {
    pub word: String,
    pub tone: Tone,
    /// For how long (ms) its end is worth seeing, 0 where it goes at once.
    pub stays: u64,
}

pub type Moving = (Vec<String>, Option<Open<Progress>>);

pub type Progresses = PageResponse<Moving>;

pub fn answer(
    ctx: &QueryCtx,
    ask: LinkProgress,
    mut progress: impl FnMut(&[String]) -> Result<Option<Progress>, Error>,
) -> Result<Progresses, Error> {
    crate::labels::each_path(ctx, "link-progress", ask.paths, ask.page, |path| {
        Ok(progress(path)?.map(Open::from))
    })
}

impl Progress {
    pub fn within(mut self, room: usize) -> Progress {
        let excess = self.past(room);
        cut(&mut self.line, excess);
        let excess = self.past(room);
        cut(&mut self.title, excess);
        if self.past(room) > 0 {
            self.stages.clear();
        }
        self
    }

    fn past(&self, room: usize) -> usize {
        abi::encode(self).len().saturating_sub(room)
    }
}

/// How much of the way is behind it, from 0 to 1, the stage under way counted half done.
pub fn share(at: u32, stages: usize) -> f32 {
    let reached = at as f32 + 0.5;
    match (at as usize) < stages {
        true => reached / stages as f32,
        false => 1.,
    }
}

pub fn cut(text: &mut String, excess: usize) {
    if excess == 0 {
        return;
    }
    let mut end = text.len().saturating_sub(excess + CUT.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    if !text.is_empty() {
        text.push_str(CUT);
    }
}

/// How any program is asked the progress of one of its links: the tag its link_progress query opens with, and that of the reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProgressAsk {
    pub query: u8,
    pub reply: u8,
}

impl ProgressAsk {
    pub fn of<Q: BorshSerialize, R: BorshSerialize>(
        query: impl FnOnce(LinkProgress) -> Q,
        reply: impl FnOnce(Progresses) -> R,
    ) -> ProgressAsk {
        let nothing = PageResponse {
            height: 0,
            items: Vec::new(),
            next: None,
        };
        let tag = |bytes: Vec<u8>| bytes.first().copied().unwrap_or_default();
        ProgressAsk {
            query: tag(abi::encode(&query(LinkProgress::default()))),
            reply: tag(abi::encode(&reply(nothing))),
        }
    }

    pub fn asked(&self, path: Vec<String>) -> Vec<u8> {
        let link = LinkProgress {
            paths: vec![path],
            page: PageRequest {
                after: None,
                limit: Some(1),
            },
        };
        abi::encode(&(self.query, link))
    }

    pub fn read(&self, answer: &[u8]) -> Option<Option<Progress>> {
        let (_, page) = answer
            .split_first()
            .filter(|(tag, _)| **tag == self.reply)?;
        let page: Progresses = abi::decode(page).ok()?;
        match page.items.into_iter().next() {
            Some((_, Some(progress))) => progress.read().map(Some),
            _ => Some(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    #[derive(BorshSerialize, BorshDeserialize)]
    enum Asked {
        Other,
        Progress(LinkProgress),
    }

    #[derive(BorshSerialize)]
    enum Replied {
        #[allow(dead_code)]
        Other,
        Progress(Progresses),
    }

    fn written() -> Progress {
        let stage = |name: &str| StageMark {
            name: name.into(),
            icon: None,
            color: Some([0x6d, 0x3f, 0xd0]),
        };
        Progress {
            title: "출시 노트 쓰기".into(),
            who: Some(21),
            line: "자료를 읽습니다".into(),
            stages: vec![stage("읽기"), stage("초안")],
            at: 1,
            running: None,
            over: None,
        }
    }

    #[test]
    fn a_reader_that_knows_no_query_of_a_program_reads_its_progress() {
        let path = vec!["7".to_owned()];
        let ask = ProgressAsk::of(Asked::Progress, Replied::Progress);
        assert_eq!((ask.query, ask.reply), (1, 1));
        let Asked::Progress(asked) = abi::decode(&ask.asked(path.clone())).unwrap() else {
            panic!("the program reads its own query");
        };
        assert_eq!(asked.paths, [path]);
        let host = MockHost::default();
        let ctx = host.query(MockHost::env("test"));
        let says = |progress: Option<Progress>| {
            let page = answer(&ctx, asked.clone(), |_| Ok(progress.clone())).unwrap();
            ask.read(&abi::encode(&Replied::Progress(page)))
        };
        assert_eq!(says(Some(written())), Some(Some(written())));
        assert_eq!(says(None), Some(None));
        assert_eq!(ask.read(&abi::encode(&Replied::Other)), None);
    }

    #[test]
    fn what_does_not_fit_gives_way_from_the_line_to_the_stages() {
        let whole = abi::encode(&written()).len();
        assert_eq!(written().within(whole), written());
        let shorter = written().within(whole - 4);
        assert_eq!(shorter.line, "자료를 읽…");
        assert_eq!(shorter.title, written().title);
        assert_eq!(shorter.stages, written().stages);
        for room in 27..whole {
            assert!(abi::encode(&written().within(room)).len() <= room);
        }
        assert_eq!(written().within(57).stages, written().stages);
        assert!(written().within(56).stages.is_empty());
    }
}
