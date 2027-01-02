//! What gave each agent at work in one place the work it is at, for a view whose rows say the work
//! before who does it: each of its marks says what asked for it, and is named as `AtWork` names its
//! work, but never by what the reader's pane says already.
use std::collections::BTreeMap;

use agents_trait::{AskedIn, Work as Mark};
use futures::future::join_all;
use resource_trait::Address;
use view::prelude::*;
use view::talk;

use crate::at_work::{Said, called};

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

/// What gave each mark of one place its work, kept current.
#[derive(Default)]
pub struct GivenHere {
    chain: String,
    asked: Vec<Mark>,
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
    let mut asked = marks.to_vec();
    asked.sort_by_cached_key(crate::mark_key);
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
            let work = given_to(reading.host(), given.chain.clone(), given.asked.clone());
            async move { Ok(work.await) }
        },
        move |view, cx| read(view, at, cx),
    );
}

async fn given_to(host: Host, chain: String, asked: Vec<Mark>) -> BTreeMap<String, Given> {
    let here = asked.iter().filter_map(|one| Some((one, one.at.as_ref()?)));
    let given = here.map(|(one, at)| {
        let (host, chain) = (&host, chain.as_str());
        async move { (crate::mark_key(one), given(host, chain, one, at).await) }
    });
    join_all(given).await.into_iter().collect()
}

async fn given(host: &Host, chain: &str, one: &Mark, at: &Address) -> Given {
    let work = Some(one).filter(|one| !one.is_held);
    let (here, root) = (at.threaded(None), at.thread());
    let asked = work.and_then(|work| work.asked.as_ref());
    let asked = asked.filter(|asked| is_said_at(asked, at));
    let asked = asked.map(|asked| asked.seq);
    let later = asked.filter(|asked| Some(*asked) != root);
    let said = root.into_iter().chain(later);
    let said = join_all(said.map(|seq| message(host, &here, seq))).await;
    let mut said: Vec<(Said, u64)> = said.into_iter().flatten().collect();
    let since = said.iter().find(|(said, _)| Some(said.seq) == asked);
    let since = since.map(|(_, at)| *at);

    let bound = work.and_then(|work| work.held_for.as_ref());
    let thing = bound.filter(|bound| !bound.is_a_room && bound.at.resource != here.resource);
    let thing = match thing {
        Some(thing) => called(host, chain, &thing.at).await,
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
fn is_said_at(asked: &AskedIn, at: &Address) -> bool {
    let said = &asked.place.at;
    let is_here = said.threaded(None) == at.threaded(None);
    let root = at.thread();
    is_here & ((said.thread() == root) | (Some(asked.seq) == root))
}

async fn message(host: &Host, at: &Address, seq: u64) -> Option<(Said, u64)> {
    let row = talk::message(host, at.clone(), seq).await.ok()??;
    let said = Said {
        at: at.clone(),
        seq,
        by: row.author.account(),
    };
    Some((said, row.time))
}
