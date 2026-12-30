//! A talk the circle holds, open or not: what its agent is at, the newest words said, and whether the
//! reader has read them, on this device or another of theirs.
use conversations_contract::{Address, Block, MsgRow, duck_links};
use harness_contract::{Mark, PageRequest};
use store::standings::Stage;
use view::accounts::Principal;
use view::design::{Rim, Stirs};
use view::labels::Standings;
use view::methods::{PartRead, ReadPart, WatchReadParts};
use view::prelude::*;
use working_view::{Doing, Hold, Turns};

use crate::{Quickchats, Shown};

/// Whom a talk is read for, and where its program runs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reader {
    pub(crate) chain: String,
    pub(crate) runs_as: String,
    pub(crate) account: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct Said {
    seq: u64,
    is_the_readers: bool,
    blocks: Vec<Block>,
    links: Vec<String>,
}

impl Said {
    fn of(row: MsgRow, reader: u64) -> Self {
        Said {
            seq: row.seq,
            is_the_readers: row.author == Principal::Account(reader),
            links: duck_links(&row.blocks).map(str::to_owned).collect(),
            blocks: row.blocks,
        }
    }
}

pub(crate) struct Talk {
    pub(crate) id: u64,
    agent: Option<u64>,
    is_just_asked: bool,
    reader: Option<Reader>,
    /// How far the reader read it, from when the host has said.
    read: Option<PartRead>,
    reading: Option<Task<()>>,
    mark: Reread<Option<Mark>>,
    turns: Turns,
    newest: Reread<Option<Said>>,
    row: Reread<Option<Shown>>,
    whose_move: Standings,
}

impl Talk {
    pub(crate) fn of(id: u64, agent: Option<u64>) -> Self {
        Talk {
            id,
            agent,
            is_just_asked: false,
            reader: None,
            read: None,
            reading: None,
            mark: Reread::default(),
            turns: Turns::default(),
            newest: Reread::default(),
            row: Reread::default(),
            whose_move: Standings::default(),
        }
    }

    /// The talk of a question that went out from here: its agent is at work on it until the network
    /// says what it is at.
    pub(crate) fn asked(id: u64, agent: u64) -> Self {
        Talk {
            is_just_asked: true,
            ..Talk::of(id, Some(agent))
        }
    }

    pub(crate) fn kept(&self) -> (u64, Option<u64>) {
        (self.id, self.agent())
    }

    pub(crate) fn follow(&mut self, reader: &Reader, cx: &mut Context<Self>) {
        if self.reader.as_ref() == Some(reader) {
            return;
        }
        self.reader = Some(reader.clone());
        let at = Address {
            resource: quickchat_contract::resource(&reader.runs_as, self.id),
            anchor: Vec::new(),
        };
        self.follow_how_far_it_is_read(&at, cx);
        let marks = harness_contract::ask::Marks {
            at: at.clone(),
            page: PageRequest::first(1),
        };
        cx.stand(
            self,
            |talk| &mut talk.mark,
            marks,
            |page| page.items.into_iter().next(),
            |talk, cx| {
                let working = talk.at_work().map(|mark| mark.conversation);
                working_view::follow(talk, |talk| &mut talk.turns, Self::rim, working, cx);
            },
        );
        let newest = conversations_contract::ask::Roots {
            at,
            viewer: Vec::new(),
            page: conversations_contract::PageRequest::first(1),
        };
        let account = reader.account;
        cx.stand(
            self,
            |talk| &mut talk.newest,
            newest,
            move |page| {
                let row = page.items.into_iter().next();
                row.map(|row| Said::of(row, account))
            },
            |talk, cx| talk.follow_whose_move(cx),
        );
        cx.stand(
            self,
            |talk| &mut talk.row,
            quickchat_contract::ask::Quickchat { quickchat: self.id },
            |row| row.map(Shown::of),
            |_, _| {},
        );
    }

    fn follow_how_far_it_is_read(&mut self, at: &Address, cx: &mut Context<Self>) {
        let part = ReadPart {
            conversation: conversations_contract::link::path(at, None).join("/"),
            thread: None,
        };
        self.reading = Some(cx.follow::<WatchReadParts>(vec![part], |talk, read, cx| {
            let read = read.unwrap_or_else(|refused| {
                let name = Quickchats::NAME;
                (cx.host()).log(format!("{name}: how far a talk is read refused: {refused}"));
                Vec::new()
            });
            talk.read = Some(read.into_iter().next().unwrap_or_default());
            cx.notify();
        }));
    }

    fn follow_whose_move(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else {
            return;
        };
        let chain = reader.chain.clone();
        let links = self.answer().map(|said| said.links.clone());
        let links = links.unwrap_or_default();
        let limit = links.len() as u64;
        let of: fn(&mut Self) -> &mut Standings = |talk| &mut talk.whose_move;
        self.whose_move.show(&chain, links, limit, cx, of);
    }

    fn at_work(&self) -> Option<&Mark> {
        self.mark.ready().and_then(Option::as_ref)
    }

    fn newest(&self) -> Option<&Said> {
        self.newest.ready().and_then(Option::as_ref)
    }

    fn answer(&self) -> Option<&Said> {
        self.newest().filter(|said| !said.is_the_readers)
    }

    fn unread(&self) -> Option<&Said> {
        let read = self.read.as_ref()?;
        let read_to = read.read_to.max(read.display_after);
        self.answer().filter(|said| Some(said.seq) > read_to)
    }

    /// An answer the reader has not read.
    pub(crate) fn unread_answer(&self) -> Option<Vec<Block>> {
        self.unread().map(|said| said.blocks.clone())
    }

    fn asks_the_reader(&self) -> bool {
        let Some((reader, answer)) = self.reader.as_ref().zip(self.answer()) else {
            return false;
        };
        answer.links.iter().any(|link| {
            let standing = self.whose_move.answer(link);
            match standing.map(|standing| &standing.stage) {
                Some(Stage::Waiting { on }) => Hold::by(on).is_on(reader.account),
                Some(Stage::Unstarted { .. } | Stage::UnderWay | Stage::Over { .. }) | None => {
                    false
                }
            }
        })
    }

    pub(crate) fn rim(&self) -> Option<Rim> {
        let doing = self.at_work();
        let doing = doing.map(|mark| self.turns.doing(mark.conversation, &mark.state));
        match doing {
            Some(Doing::Tool { .. }) => Some(Rim::Runs),
            Some(Doing::Stopped | Doing::Unanswered) => Some(Rim::Stopped),
            Some(
                Doing::Thinking
                | Doing::Reaching
                | Doing::Writing
                | Doing::Waiting
                | Doing::Retrying
                | Doing::Held,
            ) => Some(Rim::Thinks),
            None if self.is_just_asked & !self.is_mark_known() => Some(Rim::Thinks),
            None if self.asks_the_reader() => Some(Rim::AsksAPerson),
            None => self.unread().map(|said| Rim::Finished(said.seq)),
        }
    }

    pub(crate) fn agent(&self) -> Option<u64> {
        let row = self.row.ready().and_then(Option::as_ref);
        row.map(|row| row.agent).or(self.agent)
    }

    pub(crate) fn title(&self) -> String {
        let row = self.row.ready().and_then(Option::as_ref);
        row.map(|row| row.title().to_owned()).unwrap_or_default()
    }

    /// Whether this network holds no such quickchat, or none the reader may read.
    pub(crate) fn is_gone(&self) -> bool {
        matches!(self.row.ready(), Some(None))
    }

    /// Whether it stays by the circle while another is in it: its agent is at work, or it has
    /// something the reader has not read or is asked for, or not all of that is known yet.
    pub(crate) fn stays_by(&self) -> bool {
        let is_known = self.is_mark_known() & is_settled(&self.newest) & self.read.is_some();
        !is_known | self.rim().is_some()
    }

    fn is_mark_known(&self) -> bool {
        is_settled(&self.mark)
    }
}

fn is_settled<T>(read: &Reread<T>) -> bool {
    read.ready().is_some() | read.failed().is_some()
}

/// What an agent's face does while its rim says this.
pub(crate) fn stirs(rim: Option<Rim>) -> Option<Stirs> {
    match rim? {
        Rim::Thinks | Rim::Runs => Some(Stirs::AtWork { called: false }),
        Rim::AsksAPerson => Some(Stirs::Asking),
        Rim::Stopped => Some(Stirs::Stuck),
        Rim::Finished(_) => None,
    }
}
