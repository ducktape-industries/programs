//! Who works now and on what: harness's `AtWork`, each piece of work named by the program whose thing
//! it is, and what each is doing, kept current for one view. A step of one turn moves it, so a part
//! asks for what it draws of it (`Entity::tells`) and is drawn again when that alone moved.
use abi::open::Open;
use conversations_contract::{Address, PageRequest};
use futures::future::join_all;
use harness_contract::{Place, WorkNow};
use view::prelude::*;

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
        match self.turns.of(conversation) {
            Some(turn) => Doing::Tool {
                words: turn.latest.clone(),
                nth: turn.tools,
                kind: turn.kind,
                icon: turn.icon.0.clone(),
            },
            None => Doing::Thinking,
        }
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
    let rows = host.query_all(|page| harness_contract::ask::AtWork { page });
    let rows: Vec<WorkNow> = rows.await?.iter().filter_map(Open::read).collect();
    let works = rows.iter().map(|row| named(&host, &chain, row));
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

async fn named(host: &Host, chain: &str, row: &WorkNow) -> Work {
    let (on, link) = work_on(host, chain, row).await.unzip();
    Work {
        conversation: row.conversation,
        on,
        link: (link.flatten()).or_else(|| crate::work_link(chain, row.agent, row.conversation)),
    }
}

pub(crate) fn is_in_chat(place: &Place) -> bool {
    matches!(place, Place::Channel { .. } | Place::Thread { .. })
}

async fn work_on(host: &Host, chain: &str, row: &WorkNow) -> Option<Named> {
    let (room, thing) = match &row.place {
        Some(place) if is_in_chat(place) => (Some(place), None),
        place => (None, place.as_ref()),
    };
    if let Some(thing) = thing
        && let Some(named) = called(host, chain, thing).await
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
    called(host, chain, room?).await
}

pub(crate) async fn called(host: &Host, chain: &str, place: &Place) -> Option<Named> {
    let at = place.whole().address();
    let program = at.resource.program.clone();
    let label = host.query(conversations_contract::ask::PlaceLabel { at });
    let label = label.await.ok().flatten()?;
    let path: Vec<&str> = label.path.iter().map(String::as_str).collect();
    let link = ducklink::mint(chain, &program, &path);
    Some((On::Thing(label.title), link))
}

pub(crate) struct Said {
    pub(crate) at: Address,
    pub(crate) seq: u64,
    pub(crate) by: Option<u64>,
}

impl Said {
    /// Its first words, and the link that opens it.
    pub(crate) async fn words(&self, host: &Host, chain: &str) -> Option<(String, String)> {
        let path = conversations_contract::link::path(&self.at, Some(self.seq));
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let link = ducklink::mint(chain, conversations_contract::PROGRAM, &path)?;
        let message = ducklink::Link::parse(&link).ok()?;
        let words = view::preview::words(host, &message, LINES).await;
        words.filter(|words| !words.is_empty()).zip(Some(link))
    }
}

async fn what_gave_it(host: &Host, chain: &str, row: &WorkNow) -> Option<Named> {
    for said in asks(host, row).await {
        let place = Place::of(said.at.clone(), None);
        if !is_in_chat(&place) {
            match called(host, chain, &place).await {
                Some(named) => return Some(named),
                None => continue,
            }
        }
        let Some((words, link)) = said.words(host, chain).await else {
            continue;
        };
        let resource = said.at.resource;
        let room = host.query(conversations_contract::ask::Label { resource });
        let room = room.await.ok().flatten();
        let on = On::Words {
            words,
            by: said.by.filter(|by| *by != row.agent),
            room: room.map(|room| room.title),
        };
        return Some((on, Some(link)));
    }
    None
}

async fn asks(host: &Host, row: &WorkNow) -> Vec<Said> {
    let bound = row.place.as_ref();
    let bound = bound.and_then(|place| Some((place.whole().address(), place.root()?)));
    let asked = row.asked.as_ref();
    let within = asked.and_then(|asked| Some((asked.at.clone(), asked.thread?)));
    let opening = match bound.or(within) {
        Some((at, root)) => opening(host, at, root).await,
        None => None,
    };
    let asked = asked.map(|asked| Said {
        at: asked.at.clone(),
        seq: asked.seq,
        by: asked.by.account(),
    });
    let mut said: Vec<Said> = opening.into_iter().chain(asked).collect();
    said.sort_by_key(|said| said.by == Some(row.agent));
    said
}

async fn opening(host: &Host, at: Address, seq: u64) -> Option<Said> {
    let thread = host.query(conversations_contract::ask::Thread {
        resource: at.resource.clone(),
        root_seq: seq,
        viewer: Vec::new(),
        page: PageRequest::first(1),
    });
    let (root, _) = thread.await.ok()?;
    let by = root?.author.account();
    Some(Said { at, seq, by })
}
