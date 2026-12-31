//! A talk the circle holds, open or not: what its agent is at, the newest words said, and whether the
//! reader has read them, on this device or another of theirs.
use conversations_sealed::talk as agent_talk;
use std::collections::BTreeSet;

use agents_trait::{PageRequest, Which, Work};
use conversations_sealed::talk::Waits;
use encryption_role::device::Keys;
use messaging_trait::{Address, Block, Message, duck_links};
use store::standings::Stage;
use view::accounts::Principal;
use view::design::{Rim, Stirs};
use view::labels::Standings;
use view::methods::{PartRead, ReadPart, WatchReadParts};
use view::prelude::*;
use working_view::{Doing, Hold, Turns};

use crate::{Quickchats, Shown, read_quickchat};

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
    public_links: Vec<String>,
}

impl Said {
    fn of(row: Message, reader: u64, opened: &mut agent_talk::OpenedAt) -> Self {
        let public_links = match opened.is_public(row.seq) {
            true => duck_links(&row.blocks).map(str::to_owned).collect(),
            false => Vec::new(),
        };
        Said {
            seq: row.seq,
            is_the_readers: row.author == Principal::Account(reader),
            public_links,
            blocks: opened.take_blocks(row).unwrap_or_default(),
        }
    }
}

/// The newest message, and the versions of the talk's key it still waits for on this device: until one is
/// here it says nothing.
type Newest = (Option<Said>, BTreeSet<u32>);

async fn newest(host: Host, at: Address, reader: u64) -> Result<Newest, Error> {
    let newest = messaging_trait::ask::Messages {
        at: at.clone(),
        around: None,
        reader: None,
        page: messaging_trait::PageRequest::first(1),
    };
    let row = host.query(newest).await?.items.into_iter().next();
    let Some(row) = row.filter(|row| !row.deleted) else {
        return Ok(Newest::default());
    };
    let keys = Keys(host.clone());
    let page = agent_talk::open_page(&host, &keys, &at.resource, std::slice::from_ref(&row));
    let Some(mut opened) = page.await? else {
        return Ok(Newest::default());
    };
    let answer = Said::of(row, reader, &mut opened);
    Ok((Some(answer), opened.missing))
}

pub(crate) struct Talk {
    pub(crate) id: u64,
    agent: Option<u64>,
    is_just_asked: bool,
    reader: Option<Reader>,
    /// How far the reader read it, from when the host has said.
    read: Option<PartRead>,
    reading: Option<Task<()>>,
    mark: Reread<Option<Work>>,
    /// Whether the last read of the mark had its agent at work.
    was_at_work: bool,
    turns: Turns,
    newest: Reread<Newest>,
    keys: Waits,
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
            was_at_work: false,
            turns: Turns::default(),
            newest: Reread::default(),
            keys: Waits::default(),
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
        let at = Address::of(quickchat_contract::resource(&reader.runs_as, self.id));
        self.follow_how_far_it_is_read(&at, cx);
        let marks = agents_trait::ask::At {
            which: Which::At(at.clone()),
            page: PageRequest::first(1),
        };
        cx.stand(
            self,
            |talk| &mut talk.mark,
            marks,
            |page| page.items.first()?.read(),
            |talk, cx| {
                let working = talk.at_work().map(|mark| mark.conversation);
                // An agent that is done has said what it had to, and the words take longer to
                // read and open than the mark does.
                if std::mem::replace(&mut talk.was_at_work, working.is_some()) && working.is_none()
                {
                    talk.read_the_newest(cx);
                }
                working_view::follow(talk, |talk| &mut talk.turns, Self::rim, working, cx);
            },
        );
        self.read_the_talk(cx);
    }

    fn read_the_talk(&mut self, cx: &mut Context<Self>) {
        self.read_the_newest(cx);
        self.read_its_row(cx);
    }

    fn read_the_newest(&mut self, cx: &mut Context<Self>) {
        let Some(Reader {
            runs_as, account, ..
        }) = self.reader.clone()
        else {
            return;
        };
        let at = Address::of(quickchat_contract::resource(&runs_as, self.id));
        let thing = at.resource.clone();
        cx.reread_then(
            self,
            |talk| &mut talk.newest,
            move |_, reading| newest(reading.host(), at, account),
            Self::read_the_newest,
            move |talk, cx| {
                let newest = talk.newest.ready().map(|(_, lacked)| lacked.clone());
                let lacked = newest.unwrap_or_default();
                talk.keys.wait(
                    &thing,
                    &lacked,
                    |talk| &mut talk.keys,
                    Self::read_the_talk,
                    cx,
                );
                talk.follow_whose_move(cx);
                // also where nothing new was said, for whether the talk still stays by the circle
                cx.notify();
            },
        );
    }

    fn read_its_row(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else {
            return;
        };
        let (runs_as, id) = (reader.runs_as.clone(), self.id);
        let thing = quickchat_contract::resource(&runs_as, id);
        cx.reread_then(
            self,
            |talk| &mut talk.row,
            move |_, reading| read_quickchat(reading.host(), runs_as, Some(id)),
            Self::read_its_row,
            move |talk, cx| {
                if let Some(shown) = talk.row.ready().and_then(Option::as_ref) {
                    talk.keys.wait(
                        &thing,
                        &shown.shut,
                        |talk| &mut talk.keys,
                        Self::read_the_talk,
                        cx,
                    );
                }
                cx.notify();
            },
        );
    }

    fn follow_how_far_it_is_read(&mut self, at: &Address, cx: &mut Context<Self>) {
        let part = ReadPart {
            conversation: messaging_trait::link::path(at, None).join("/"),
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
        let links = self.answer().map(|said| said.public_links.clone());
        let links = links.unwrap_or_default();
        let limit = links.len() as u64;
        let of: fn(&mut Self) -> &mut Standings = |talk| &mut talk.whose_move;
        self.whose_move.show(&chain, links, limit, cx, of);
    }

    fn at_work(&self) -> Option<&Work> {
        self.mark.ready().and_then(Option::as_ref)
    }

    fn newest(&self) -> Option<&Said> {
        let (newest, _) = self.newest.ready()?;
        newest.as_ref()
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
        answer.public_links.iter().any(|link| {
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
        let doing = doing.map(|mark| self.turns.doing(mark));
        match doing {
            Some(Doing::Tool { .. }) => Some(Rim::Runs),
            Some(Doing::Stopped | Doing::Unanswered) => Some(Rim::Stopped),
            Some(
                Doing::Thinking
                | Doing::Reaching { .. }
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

    pub(crate) fn shown(&self) -> Option<Shown> {
        self.row.ready().cloned().flatten()
    }

    /// Whether this network holds no such quickchat, or none the reader may read.
    pub(crate) fn is_gone(&self) -> bool {
        matches!(self.row.ready(), Some(None))
    }

    /// Whether it stays by the circle while another is in it: its agent is at work, or it has
    /// something the reader has not read or is asked for, or not all of that is known yet.
    pub(crate) fn stays_by(&self) -> bool {
        let is_newest_known = is_settled(&self.newest) & !self.newest.is_behind();
        let is_known = self.is_mark_known() & is_newest_known & self.read.is_some();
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
