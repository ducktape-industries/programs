//! Now: who works at this moment and on what, and under them the last thing everyone else of the
//! network did, newest first, read a page at a time as the reader scrolls (README).
use std::collections::BTreeMap;

use futures::StreamExt as _;
use futures::future::join_all;
use newest_view::{Did, Place};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::Accounts;
use view::host::Page;
use view::methods::{BlobManifest, ChainHeads, HostSession, HostShowing, HostTitle, Session};
use view::pictures::blob_get_id;
use view::prelude::*;
use working_view::{AtWork, SaysWork, follow_work};

mod hands;
#[cfg(test)]
mod tests;
mod ui;
mod walk;

use hands::{Hands, Soon};

const SHOWING: &str = "now";
const LINES: u64 = 4;

#[derive(Clone, Debug, PartialEq)]
struct Line {
    did: Did,
    place: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Now {
    #[serde(skip)]
    reader: Option<(String, Option<u64>)>,
    #[serde(skip)]
    at_work: AtWork,
    #[serde(skip)]
    lines: Option<Paged<Line, Now>>,
    #[serde(skip)]
    now: Option<u64>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    hands: BTreeMap<u64, Hands>,
    #[serde(skip)]
    asleep: Hands,
    #[serde(skip)]
    stood: Option<u64>,
    #[serde(skip)]
    walk: walk::Walk,
    #[serde(skip)]
    ends: Soon<()>,
    #[serde(skip)]
    lays: Soon<u64>,
    #[serde(skip)]
    settles: Soon<u64>,
    #[serde(skip)]
    is_narrow: bool,
    #[serde(skip)]
    came: design::Arrivals<u64>,
    #[serde(skip)]
    newest: design::Moves<(), u64>,
    #[serde(skip)]
    turned: design::Moves<u64, bool>,
    #[serde(skip)]
    titles: design::Moves<u64, String>,
    #[serde(skip)]
    last_words: design::Moves<(), u64>,
    #[serde(skip)]
    tools: design::Moves<u64, String>,
}

impl View for Now {
    const NAME: &'static str = "Now";
    const DESCRIPTION: &'static str = "Who on this network works at this moment, on what and with which tool, and the last thing every other person and agent did, where and how long ago.";
    const ICON: &'static str = "icons/activity.svg";
    const TINT: Tint = Tint::Lime;
    const ORDER: Option<u32> = Some(3);
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Blob,
        Capability::Store,
        Capability::Host,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.host().notify::<HostTitle>(Self::NAME.to_owned());
        cx.host().notify::<HostShowing>(SHOWING.to_owned());
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.ticks(head.time, cx),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
    }
}

export_view!(Now);

impl SaysWork for Now {
    fn work(&self) -> &AtWork {
        &self.at_work
    }

    fn work_mut(&mut self) -> &mut AtWork {
        &mut self.at_work
    }

    fn work_moved(&mut self, _: &mut Context<Self>) {
        let busy = self.at_work.busy().into_iter().flatten();
        let busy: BTreeMap<u64, usize> = busy.map(|busy| (busy.agent, busy.works.len())).collect();
        let is_one_at_rest = self.hands.keys().any(|agent| !busy.contains_key(agent));
        if is_one_at_rest {
            self.ends.begin(());
        }
        self.hands.retain(|agent, _| busy.contains_key(agent));
        for (agent, count) in busy {
            let hands = self.hands.entry(agent).or_default();
            if count == 1 {
                hands.is_laid = false;
                hands.let_go();
            }
        }
        self.settles = Soon::default();
    }
}

impl Now {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let reader = Some((session.chain_id.clone(), session.account));
        let the_same = session.chain_id.is_empty() | (self.reader == reader);
        if the_same {
            return;
        }
        (self.reader, self.lines) = (reader, None);
        let chain = session.chain_id;
        follow_work(self, &chain, cx);
        self.lines = Some(Paged::new(
            move |reading, after| lines(reading.host(), chain.clone(), after),
            |view: &mut Now| view.lines.as_mut(),
            cx,
        ));
        cx.notify();
    }

    fn ticks(&mut self, time: u64, cx: &mut Context<Self>) {
        let lines = self.lines.as_ref().map_or(&[][..], Paged::rows);
        let reads_otherwise = self.now.is_none_or(|drawn| {
            let aged = |at: u64| design::ago(drawn, at) != design::ago(time, at);
            let mut listed = lines
                .iter()
                .filter(|line| !self.at_work.works(line.did.who));
            listed.any(|line| line.did.at.is_some_and(aged))
        });
        if reads_otherwise {
            self.now = Some(time);
            cx.notify();
        }
    }

    fn read_on(&mut self, cx: &mut Context<Self>) {
        if let Some(lines) = &mut self.lines {
            lines.more(cx);
        }
    }
}

async fn lines(host: Host, chain: String, mut after: Option<Vec<u8>>) -> Result<Page<Line>, Error> {
    loop {
        let (kept, next) = newest_view::page(&host, after, None).await?;
        let at_once = kept.len().max(1);
        let worded = newest_view::worded(&host, &chain, kept, at_once, LINES);
        let did: Vec<Did> = worded.collect().await;
        let lines = join_all(did.into_iter().map(|did| placed(&host, did))).await;
        let is_an_answer = !lines.is_empty() | next.is_none();
        if is_an_answer {
            return Ok((lines, next));
        }
        after = next;
    }
}

async fn placed(host: &Host, did: Did) -> Line {
    let place = match &did.place {
        Place::Named(name) => name.clone(),
        Place::Program(program) => {
            let short = || program.rsplit('/').next().unwrap_or(program).to_owned();
            named(host, program).await.unwrap_or_else(short)
        }
    };
    Line { did, place }
}

async fn named(host: &Host, program: &str) -> Option<String> {
    let program = program.to_owned();
    let asked = host.query(programs_contract::ask::Program(program)).await;
    let (_, entry) = asked.ok()?;
    let code = blob_get_id(&entry?.code);
    let carried = host.ask::<BlobManifest>(code).await.ok()??.view?;
    Some(carried.manifest?.name)
}
