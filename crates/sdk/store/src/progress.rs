//! The link_progress contract: how far along what each of a program's own duck:// link paths names
//! is, for a reader that shows it outside the program's own view and keeps it moving there. The
//! program announces at the thing's address what changes its answer.
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::preview::Tone;
use program::{Error, QueryCtx};
use serde::{Deserialize, Serialize};

use crate::drawn::{PanelDrawn, PanelFrame};
use crate::{PageRequest, PageResponse};

mod look;
pub use look::look;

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
    /// The look its program gives it, one drawing at most for a size, on a card (`PanelFrame::Card`) and
    /// where a widget shows it alone. It comes where one link alone is asked, for a reader that asks
    /// several draws none of them so. None from a program that draws none, and a size it draws none for,
    /// look as `look` has them.
    #[serde(skip)]
    pub drawn: Later<Option<Vec<Open<PanelDrawn>>>>,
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

/// `drawn` is asked for the look of what `progress` says.
pub fn answer(
    ctx: &QueryCtx,
    ask: LinkProgress,
    mut progress: impl FnMut(&[String]) -> Result<Option<Progress>, Error>,
    drawn: impl Fn(&Progress) -> Result<Vec<Open<PanelDrawn>>, Error>,
) -> Result<Progresses, Error> {
    let alone = ask.paths.len() == 1;
    crate::labels::each_path(ctx, "link-progress", ask.paths, ask.page, |path| {
        let Some(mut progress) = progress(path)? else {
            return Ok(None);
        };
        if alone {
            progress.drawn = Later(Some(drawn(&progress)?));
        }
        Ok(Some(Open::from(progress)))
    })
}

impl Progress {
    /// What a card's push says of it in `room` bytes: to a device that `draws`, the card its program drew
    /// in place of the words it is drawn of, and to any other, or where that does not fit, those words.
    pub fn within(mut self, room: usize, draws: bool) -> Progress {
        let card = self.carded();
        self.drawn = Later(None);
        if let Some(card) = card.filter(|_| draws) {
            let told = Progress {
                title: String::new(),
                line: String::new(),
                stages: Vec::new(),
                drawn: Later(Some(card)),
                ..self.clone()
            };
            if told.past(room) == 0 {
                return told;
            }
        }
        let excess = self.past(room);
        cut(&mut self.line, excess);
        let excess = self.past(room);
        cut(&mut self.title, excess);
        if self.past(room) > 0 {
            self.stages.clear();
        }
        self
    }

    /// All a card shows, where its program drew the card itself: the words are not there for a device to draw
    /// the rest from.
    fn carded(&self) -> Option<Vec<Open<PanelDrawn>>> {
        let of = |drawn: &[Open<PanelDrawn>], frame: PanelFrame| {
            let is =
                |drawn: &&Open<PanelDrawn>| drawn.read().is_some_and(|drawn| drawn.frame == frame);
            drawn.iter().find(is).cloned()
        };
        let own = self.drawn.0.as_deref()?;
        let card = of(own, PanelFrame::Card)?;
        let usual = look(self, None);
        let beside = [PanelFrame::Sign, PanelFrame::Tail];
        let beside = beside.map(|frame| of(own, frame).or_else(|| of(&usual, frame)));
        Some([Some(card)].into_iter().chain(beside).flatten().collect())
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
            drawn: Later(None),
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
        let drawn = Progress {
            drawn: Later(Some(look(&written(), None))),
            ..written()
        };
        let answered = |asked: LinkProgress, progress: Option<Progress>| {
            let look = |progress: &Progress| Ok(look(progress, None));
            answer(&ctx, asked, |_| Ok(progress.clone()), look).unwrap()
        };
        let says = |progress: Option<Progress>| {
            let page = answered(asked.clone(), progress);
            ask.read(&abi::encode(&Replied::Progress(page)))
        };
        assert_eq!(says(Some(written())), Some(Some(drawn)));
        assert_eq!(says(None), Some(None));
        assert_eq!(ask.read(&abi::encode(&Replied::Other)), None);
        let several = LinkProgress {
            paths: vec![vec!["7".into()], vec!["8".into()]],
            page: PageRequest {
                after: None,
                limit: Some(2),
            },
        };
        for (_, progress) in answered(several, Some(written())).items {
            assert_eq!(progress.unwrap().read(), Some(written()));
        }
    }

    #[test]
    fn a_reader_from_before_the_look_and_a_push_filled_with_zeros_read_the_rest() {
        type Before = (String, Option<u64>, String, Vec<StageMark>, u32);
        let drawn = Progress {
            drawn: Later(Some(look(&written(), Some("tech")))),
            ..written()
        };
        let (title, _, line, stages, at): Before =
            Open::carried(abi::encode(&drawn)).read().unwrap();
        assert_eq!((title, line), (drawn.title, drawn.line));
        assert_eq!((stages, at), (drawn.stages, drawn.at));
        let mut before = abi::encode(&written());
        assert_eq!(before.pop(), Some(0), "a writer from before says no look");
        for zeros in 0..6 {
            let filled = [before.clone(), vec![0; zeros]].concat();
            assert_eq!(Open::carried(filled).read(), Some(written()));
        }
    }

    #[test]
    fn a_card_that_draws_is_told_its_drawing_and_another_or_one_too_narrow_its_words() {
        let long = Progress {
            title: "아이폰에 쓸 만한 위젯을 더 만든다 ".repeat(9),
            line: "자료를 읽고 그림을 그립니다 ".repeat(20),
            stages: ["조사", "그림", "만들기", "검토", "내보내기"]
                .map(|name| StageMark {
                    name: name.into(),
                    icon: Some("🎨".into()),
                    color: Some([0x6d, 0x3f, 0xd0]),
                })
                .to_vec(),
            at: 2,
            ..written()
        };
        let drawn = |frames: Vec<Open<PanelDrawn>>| Progress {
            drawn: Later(Some(frames)),
            ..long.clone()
        };
        let whole = drawn(look(&long, Some("tech")));
        let frames = |told: &Progress| -> Vec<PanelFrame> {
            let drawn = told.drawn.0.iter().flatten();
            drawn.map(|drawn| drawn.read().unwrap().frame).collect()
        };
        let card = [PanelFrame::Card, PanelFrame::Sign, PanelFrame::Tail];
        let told = whole.clone().within(900, true);
        assert_eq!((told.title.as_str(), told.line.as_str()), ("", ""));
        assert_eq!((told.who, told.at), (Some(21), 2));
        assert_eq!(frames(&told), card);
        let mut card_alone = look(&long, Some("tech"));
        card_alone.retain(|drawn| drawn.read().unwrap().frame == PanelFrame::Card);
        let beside = "its sign and tail are as usual";
        assert_eq!(
            frames(&drawn(card_alone).within(900, true)),
            card,
            "{beside}"
        );
        assert!(abi::encode(&told).len() <= 900);
        let words = long.clone().within(900, false);
        assert!(words.title.starts_with("아이폰에"));
        assert_eq!(whole.clone().within(900, false), words);
        assert_eq!(
            whole.clone().within(300, true),
            long.clone().within(300, false)
        );
        let widgets = look(&long, None)
            .into_iter()
            .filter(|drawn| drawn.read().unwrap().frame != PanelFrame::Card);
        assert_eq!(drawn(widgets.collect()).within(900, true), words);
    }

    #[test]
    fn what_does_not_fit_gives_way_from_the_line_to_the_stages() {
        let whole = abi::encode(&written()).len();
        let within = |room| written().within(room, false);
        assert_eq!(within(whole), written());
        let shorter = within(whole - 4);
        assert_eq!(shorter.line, "자료를 읽…");
        assert_eq!(shorter.title, written().title);
        assert_eq!(shorter.stages, written().stages);
        for room in 28..whole {
            assert!(abi::encode(&within(room)).len() <= room);
        }
        assert_eq!(within(58).stages, written().stages);
        assert!(within(57).stages.is_empty());
    }
}
