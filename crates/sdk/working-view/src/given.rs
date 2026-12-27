//! What gave each agent at work in one place the work it is at, for a view whose rows say the work
//! before who does it: harness's `WorkOf` for the conversations its `Marks` hold and no others, each
//! named as `AtWork` names it, but never by what the reader's pane says already.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use conversations_contract::{Address, PageRequest};
use futures::future::join_all;
use harness_contract::{ActivityState, AskedIn, Mark, Place, WorkNow};
use view::prelude::*;

use crate::at_work::{Said, called, is_in_chat};

/// What gave one mark its work, as far as it could be read, and when it was asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    thing: Option<String>,
    said: Vec<(u64, String)>,
    topic: Option<String>,
    since: Option<u64>,
}

impl Given {
    /// What the work is called in a pane that shows the whole place, or the one thread `root` opened.
    pub fn called(&self, root: Option<u64>) -> Option<&str> {
        let mut said = self.said.iter().filter(|(seq, _)| Some(*seq) != root);
        let said = said.next().map(|(_, words)| words);
        let name = self.thing.as_ref().or(said).or(self.topic.as_ref());
        name.map(String::as_str)
    }

    /// When it was asked for (ms), where that was said in the place it is read for.
    pub fn since(&self) -> Option<u64> {
        self.since
    }
}

/// One mark as far as what gave it goes, which no step of its turn moves.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    key: String,
    agent: u64,
    conversation: u64,
    place: Place,
    is_held: bool,
}

impl From<&Mark> for Asked {
    fn from(mark: &Mark) -> Self {
        Asked {
            key: crate::mark_key(mark),
            agent: mark.agent,
            conversation: mark.conversation,
            place: mark.place.clone(),
            is_held: mark.state == ActivityState::Held,
        }
    }
}

/// What gave each mark of one place its work: one question for them all, kept current.
#[derive(Default)]
pub struct GivenHere {
    chain: String,
    asked: Vec<Asked>,
    answered: Reread<BTreeMap<String, Given>>,
}

impl GivenHere {
    pub fn of(&self, mark: &Mark) -> Option<&Given> {
        self.answered.ready()?.get(&crate::mark_key(mark))
    }
}

/// Reads what gave exactly these marks their work, on the network `chain` names; with none, lets go
/// of what it read.
pub fn follow_given<V: 'static>(
    view: &mut V,
    at: fn(&mut V) -> &mut GivenHere,
    chain: &str,
    marks: &[Mark],
    cx: &mut Context<V>,
) {
    let mut asked: Vec<Asked> = marks.iter().map(Asked::from).collect();
    asked.sort_by(|a, b| a.key.cmp(&b.key));
    let given = at(view);
    if (given.chain == chain) & (given.asked == asked) {
        return;
    }
    if asked.is_empty() {
        *given = GivenHere::default();
        return;
    }
    (given.chain, given.asked) = (chain.to_owned(), asked);
    read(view, at, cx);
}

fn read<V: 'static>(view: &mut V, at: fn(&mut V) -> &mut GivenHere, cx: &mut Context<V>) {
    cx.reread(
        view,
        move |view| &mut at(view).answered,
        move |view, reading| {
            let given = at(view);
            given_to(reading.host(), given.chain.clone(), given.asked.clone())
        },
        move |view, cx| read(view, at, cx),
    );
}

async fn given_to(
    host: Host,
    chain: String,
    asked: Vec<Asked>,
) -> Result<BTreeMap<String, Given>, Error> {
    let conversations: BTreeSet<u64> = asked.iter().map(|one| one.conversation).collect();
    let conversations: Vec<u64> = conversations.into_iter().collect();
    let rows = host.query_all(|page| harness_contract::ask::WorkOf {
        conversations: conversations.clone(),
        page,
    });
    let rows = rows.await?;
    let rows = rows.iter().filter_map(Open::<WorkNow>::read);
    let rows: BTreeMap<u64, WorkNow> = rows.map(|row| (row.conversation, row)).collect();
    let given = asked.iter().map(|one| {
        let work = rows.get(&one.conversation).filter(|_| !one.is_held);
        given(&host, &chain, one, work)
    });
    let given = join_all(given).await;
    let keys = asked.iter().map(|one| one.key.clone());
    Ok(keys.zip(given).collect())
}

async fn given(host: &Host, chain: &str, one: &Asked, work: Option<&WorkNow>) -> Given {
    let (here, root) = (one.place.address(), one.place.root());
    let asked = work.and_then(|work| work.asked.as_ref());
    let asked = asked.filter(|asked| is_said_at(asked, &one.place));
    let asked = asked.map(|asked| asked.seq);
    let later = asked.filter(|asked| Some(*asked) != root);
    let said = root.into_iter().chain(later);
    let said = join_all(said.map(|seq| message(host, &here, seq))).await;
    let mut said: Vec<(Said, u64)> = said.into_iter().flatten().collect();
    let since = said.iter().find(|(said, _)| Some(said.seq) == asked);
    let since = since.map(|(_, at)| *at);

    let bound = work.and_then(|work| work.place.as_ref());
    let thing = bound.filter(|place| !is_in_chat(place) && place.resource() != here.resource);
    let thing = match thing {
        Some(thing) => called(host, chain, thing).await,
        None => None,
    };
    if let Some((on, _)) = thing {
        return Given {
            thing: Some(on.words().to_owned()),
            since,
            ..Given::default()
        };
    }
    said.sort_by_key(|(said, _)| said.by == Some(one.agent));
    let words = said.iter().map(|(said, _)| said.words(host, chain));
    let words = join_all(words).await;
    let said = said.iter().zip(words);
    let said = said.filter_map(|((said, _), words)| Some((said.seq, words?.0)));
    let topic = work.and_then(|work| work.topic.clone());
    Given {
        thing: None,
        said: said.collect(),
        topic: topic.filter(|topic| !topic.trim().is_empty()),
        since,
    }
}

// What was asked for elsewhere, while this mark goes on here, gave another piece of work.
fn is_said_at(asked: &AskedIn, place: &Place) -> bool {
    let is_here = Place::of(asked.at.clone(), None).address() == place.address();
    let root = place.root();
    is_here & ((asked.thread == root) | (Some(asked.seq) == root))
}

async fn message(host: &Host, at: &Address, seq: u64) -> Option<(Said, u64)> {
    let around = host.query(conversations_contract::ask::MessagesAroundAt {
        at: at.clone(),
        seq,
        viewer: Vec::new(),
        page: PageRequest::first(1),
    });
    let rows = around.await.ok()?;
    let row = rows.into_iter().find(|row| row.seq == seq)?;
    let said = Said {
        at: at.clone(),
        seq,
        by: row.author.account(),
    };
    Some((said, row.time))
}
