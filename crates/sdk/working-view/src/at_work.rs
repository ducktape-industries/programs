//! Who works now and on what, as `agents` says it (`At`), each piece of work named by the program whose thing
//! it is, and what each is doing, kept current for one view. A step of one turn moves it, so a part
//! asks for what it draws of it (`Entity::tells`) and is drawn again when that alone moved.
use abi::open::Open;
use agents_trait::{Stood, Which, Work as Row};
use futures::future::join_all;
use resource_trait::Address;
use view::prelude::*;
use view::talk;

use crate::{Doing, Turns};

const LINES: u64 = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Busy {
    pub agent: u64,
    pub works: Vec<Work>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub conversation: u64,
    pub on: Option<On>,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum On {
    Thing(String),
    Words {
        words: String,
        by: Option<u64>,
        room: Option<String>,
    },
    Topic(String),
}

impl On {
    pub fn words(&self) -> &str {
        match self {
            On::Thing(name) => name,
            On::Words { words, .. } => words,
            On::Topic(topic) => topic,
        }
    }
}

#[derive(Default)]
pub struct AtWork {
    chain: String,
    busy: Reread<Vec<Busy>>,
    turns: Turns,
}

impl AtWork {
    /// Reads who works on the network `chain` names, and keeps it current.
    pub fn follow(&mut self, chain: &str, cx: &mut Context<Self>) {
        if self.chain == chain {
            return;
        }
        *self = AtWork {
            chain: chain.to_owned(),
            ..AtWork::default()
        };
        cx.notify();
        self.read(cx);
    }

    /// Lets go of what it read, and asks for no more.
    pub fn rest(&mut self, cx: &mut Context<Self>) {
        if !self.chain.is_empty() {
            *self = AtWork::default();
            cx.notify();
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |work| &mut work.busy,
            |work, reading| busy(reading.host(), work.chain.clone(), work.order()),
            Self::read,
            Self::follow_turns,
        );
    }

    fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let works = self
            .busy()
            .into_iter()
            .flatten()
            .flat_map(|busy| &busy.works);
        let conversations: Vec<u64> = works.map(|work| work.conversation).collect();
        let of: fn(&mut Self) -> &mut Turns = |work| &mut work.turns;
        crate::follow(self, of, Self::shows, conversations, cx);
    }

    pub fn chain(&self) -> &str {
        &self.chain
    }

    pub fn is_read(&self) -> bool {
        !matches!(&*self.busy, Loadable::Idle | Loadable::Loading(_))
    }

    pub fn busy(&self) -> Option<&[Busy]> {
        self.busy.ready().map(Vec::as_slice)
    }

    pub fn works(&self, agent: u64) -> bool {
        self.of(agent).is_some()
    }

    /// What one agent has at work, once it is read.
    pub fn of(&self, agent: u64) -> Option<&Busy> {
        let mut busy = self.busy().into_iter().flatten();
        busy.find(|busy| busy.agent == agent)
    }

    /// Who works, in the order they began, and how many things each is at; nothing until it is read.
    pub fn who(&self) -> Option<Vec<(u64, usize)>> {
        let busy = self.busy()?.iter();
        Some(busy.map(|busy| (busy.agent, busy.works.len())).collect())
    }

    pub fn doing(&self, conversation: u64) -> Doing {
        self.turns.doing_at_work(conversation)
    }

    pub(crate) fn order(&self) -> Order {
        let agents = self.busy().into_iter().flatten();
        let works = |busy: &Busy| busy.works.iter().map(|work| work.conversation).collect();
        agents.map(|busy| (busy.agent, works(busy))).collect()
    }

    fn shows(&self) -> Vec<(u64, Doing)> {
        let works = self.busy().into_iter().flatten();
        let works = works.flat_map(|busy| &busy.works);
        works
            .map(|work| (work.conversation, self.doing(work.conversation)))
            .collect()
    }
}

type Order = Vec<(u64, Vec<u64>)>;

async fn busy(host: Host, chain: String, stood: Order) -> Result<Vec<Busy>, Error> {
    let agents = host.seat(agents_trait::NAME).await?;
    let rows = host.query_all(|page| agents_trait::ask::At {
        which: Which::AtWork,
        page,
    });
    let rows: Vec<Row> = rows.await?.iter().filter_map(Open::read).collect();
    let works = rows.iter().map(|row| named(&host, &chain, &agents, row));
    let works = join_all(works).await;
    let mut busy: Vec<Busy> = Vec::new();
    for (row, work) in rows.iter().zip(works) {
        match busy.last_mut().filter(|busy| busy.agent == row.agent) {
            Some(same) => same.works.push(work),
            None => busy.push(Busy {
                agent: row.agent,
                works: vec![work],
            }),
        }
    }
    in_the_order_they_began(&mut busy, &stood);
    Ok(busy)
}

fn in_the_order_they_began(busy: &mut [Busy], stood: &Order) {
    for agent in busy.iter_mut() {
        let stood = stood.iter().find(|(stood, _)| *stood == agent.agent);
        let place = |work: &Work| {
            let before = stood.and_then(|(_, works)| {
                let mut works = works.iter();
                works.position(|stood| *stood == work.conversation)
            });
            (before.is_none(), before, work.conversation)
        };
        agent.works.sort_by_key(place);
    }
    busy.sort_by_key(|agent| {
        let before = stood.iter().position(|(stood, _)| *stood == agent.agent);
        let oldest = agent.works.first().map(|work| work.conversation);
        (before.is_none(), before, oldest)
    });
}

type Named = (On, Option<String>);

async fn named(host: &Host, chain: &str, agents: &str, row: &Row) -> Work {
    let (on, link) = work_on(host, chain, row).await.unzip();
    let its_own = || crate::work_link(chain, agents, row.agent, row.conversation);
    Work {
        conversation: row.conversation,
        on,
        link: link.flatten().or_else(its_own),
    }
}

async fn work_on(host: &Host, chain: &str, row: &Row) -> Option<Named> {
    let (room, thing) = match &row.held_for {
        Some(place) if place.is_a_room => (Some(place), None),
        place => (None, place.as_ref()),
    };
    if let Some(thing) = thing
        && let Some(named) = called(host, chain, &thing.at).await
    {
        return Some(named);
    }
    if let Some(named) = what_gave_it(host, chain, row).await {
        return Some(named);
    }
    let topic = row.topic.clone().filter(|topic| !topic.trim().is_empty());
    if let Some(topic) = topic {
        return Some((On::Topic(topic), None));
    }
    called(host, chain, &room?.at).await
}

pub(crate) async fn called(host: &Host, chain: &str, at: &Address) -> Option<Named> {
    let at = at.threaded(None);
    let program = at.resource.program.clone();
    let label = talk::label(host, &at).await.ok().flatten()?;
    let path: Vec<&str> = label.path.iter().map(String::as_str).collect();
    let link = ducklink::mint(chain, &program, &path);
    Some((On::Thing(label.title), link))
}

pub(crate) struct Said {
    /// In no thread of the place.
    pub(crate) at: Address,
    pub(crate) seq: u64,
    pub(crate) by: Option<u64>,
}

impl Said {
    /// Its first words, and the link that opens it.
    pub(crate) async fn words(&self, host: &Host, chain: &str) -> Option<(String, String)> {
        let path = messaging_trait::link::path(&self.at, Some(self.seq));
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let talks = host.seat(messaging_trait::NAME).await.ok()?;
        let link = ducklink::mint(chain, &talks, &path)?;
        let message = ducklink::Link::parse(&link).ok()?;
        let words = view::preview::words(host, &message, LINES).await;
        words.filter(|words| !words.is_empty()).zip(Some(link))
    }
}

async fn what_gave_it(host: &Host, chain: &str, row: &Row) -> Option<Named> {
    for (said, is_in_a_room) in asks(host, row).await {
        if !is_in_a_room {
            match called(host, chain, &said.at).await {
                Some(named) => return Some(named),
                None => continue,
            }
        }
        let Some((words, link)) = said.words(host, chain).await else {
            continue;
        };
        let room = Address::of(said.at.resource);
        let room = talk::label(host, &room).await.ok().flatten();
        let on = On::Words {
            words,
            by: said.by.filter(|by| *by != row.agent),
            room: room.map(|room| room.title),
        };
        return Some((on, Some(link)));
    }
    None
}

/// The messages that gave it, first the one to call it by, and whether each was said in a room.
async fn asks(host: &Host, row: &Row) -> Vec<(Said, bool)> {
    let in_a_thread = |place: &Stood| Some((place.clone(), place.at.thread()?));
    let asked = row.asked.as_ref();
    let bound = row.held_for.as_ref().and_then(in_a_thread);
    let within = asked.and_then(|asked| in_a_thread(&asked.place));
    let opening = match bound.or(within) {
        Some((place, root)) => {
            let said = opening(host, place.at.threaded(None), root).await;
            said.map(|said| (said, place.is_a_room))
        }
        None => None,
    };
    let asked = asked.map(|asked| {
        let said = Said {
            at: asked.place.at.threaded(None),
            seq: asked.seq,
            by: asked.by.account(),
        };
        (said, asked.place.is_a_room)
    });
    let mut said: Vec<(Said, bool)> = opening.into_iter().chain(asked).collect();
    said.sort_by_key(|(said, _)| said.by == Some(row.agent));
    said
}

async fn opening(host: &Host, at: Address, seq: u64) -> Option<Said> {
    let root = talk::message(host, at.clone(), seq).await.ok()?;
    let by = root?.author.account();
    Some(Said { at, seq, by })
}
