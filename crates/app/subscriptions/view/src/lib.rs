//! Now: agents at work, requests for this reader, the fitted root of the tasks role and a fold of recent activity.

#[macro_use(say)]
extern crate view as _;

use std::collections::BTreeMap;

use futures::StreamExt as _;
use futures::future::join_all;
use newest_view::{Did, Place};
use serde::{Deserialize, Serialize};
use subscriptions_contract::NOW;
use subscriptions_contract::link::seeks_wait;
use view::accounts::Accounts;
use view::host::Page;
use view::methods::{
    AnswerItem, BlobManifest, ChainHeads, HostSession, HostShowing, ItemIs, Session, WatchItemAsks,
};
use view::pictures::blob_get_id;
use view::prelude::*;
use view::{Paged, Seat, Visits};
use working_view::AtWork;

mod hands;
#[cfg(test)]
mod tests;
mod ui;
mod waits;
mod walk;

use hands::Hands;

const LINES: u64 = 4;

#[derive(Clone, Debug, PartialEq)]
struct Line {
    did: Did,
    place: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Now {
    reader: Option<(String, Option<u64>)>,
    /// Whose screen an agent's page is on.
    #[serde(default)]
    people: Seat,
    #[serde(default)]
    tasks: Seat,
    #[serde(default)]
    history_open: bool,
    #[serde(default)]
    history_pressed: bool,
    #[serde(skip)]
    history_room: ui::HistoryRoom,
    #[serde(default)]
    waits: waits::Waits,
    #[serde(skip)]
    scroll: view::ScrollHandle,
    #[serde(skip)]
    seek_wait: bool,
    #[serde(skip)]
    visits: Visits,
    #[serde(skip)]
    attention: ui::Attention,
    #[serde(skip)]
    panel_gone: design::wanted::Wanted<bool>,
    #[serde(skip)]
    at_work: Option<Entity<AtWork>>,
    #[serde(skip)]
    lines: Option<Paged<Line, Now>>,
    /// The screen has stood for this reader: nothing read later takes it back.
    #[serde(skip)]
    has_stood: bool,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    hands: BTreeMap<u64, Entity<Hands>>,
    #[serde(skip)]
    asleep: Hands,
    #[serde(skip)]
    stood: Option<u64>,
    #[serde(skip)]
    walk: walk::Walk,
    #[serde(skip)]
    shape: ui::Shape,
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
    const NAME: &'static str = crate::sentences::now.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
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
        Capability::Op,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(200.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.history_pressed |= self.history_open;
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow_seat(
            self,
            abi::role::IDENTITY,
            |view| &mut view.people,
            |_, _| {},
        );
        cx.follow_seat(
            self,
            tasks_trait::NAME,
            |view| &mut view.tasks,
            |view, cx| view.let_go(cx),
        );
        let at_work = cx.new(|_| AtWork::default());
        cx.observe(&at_work, |view, _, cx| view.work_moved(cx))
            .detach();
        self.at_work = Some(at_work);
        cx.heed(&self.panel_gone, |view, _, cx| view.settle_panel(cx))
            .detach();
        cx.observe_self(|_, _, cx| {
            cx.set_title(say!(now));
        })
        .detach();
        cx.follow::<WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = match seeks_wait(&ask.route) {
                    Some(_) => NOW.to_owned(),
                    None => String::new(),
                };
                cx.host()
                    .notify::<AnswerItem>(ItemIs { ask: ask.ask, item });
            }
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.host().notify::<HostShowing>(NOW.to_owned());
        self.reads(cx);
        Visits::follow_links(
            cx,
            |view| &mut view.visits,
            seeks_wait,
            |view, seeks, cx| {
                view.seek_wait = seeks;
                if !seeks {
                    view.scroll.set_offset(Default::default());
                }
                view.let_go(cx);
            },
        );
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.seated(session, cx),
            Err(refused) => cx.log_refused("the session", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refused) => cx.log_refused("the chain's heads", &refused),
        })
        .detach();
    }
}

export_view!(Now);

impl Now {
    fn work(&self) -> &Entity<AtWork> {
        self.at_work.as_ref().expect("held since the view attached")
    }

    /// Each agent at work has a hand of its own, which its row alone is drawn by.
    fn work_moved(&mut self, cx: &mut Context<Self>) {
        if self.attention.holds_work() {
            return;
        }
        let who = self.work().get().who().unwrap_or_default();
        let busy: BTreeMap<u64, usize> = who.into_iter().collect();
        self.hands.retain(|agent, _| busy.contains_key(agent));
        for (agent, count) in busy {
            let hands = self.hands.entry(agent);
            let hands = hands.or_insert_with(|| cx.new(|_| Hands::default()));
            if count == 1 {
                hands.update(cx, Hands::holds_one);
            }
        }
        if self.attention.holds() {
            self.hold_work(cx);
        }
    }

    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let reader = Some((session.chain_id.clone(), session.account));
        let the_same = session.chain_id.is_empty() | (self.reader == reader);
        if the_same {
            return;
        }
        if self.reader.is_some() {
            self.seek_wait = false;
        }
        self.waits = waits::Waits::default();
        self.reader = reader;
        self.reads(cx);
    }

    fn reads(&mut self, cx: &mut Context<Self>) {
        let Some((chain, _)) = self.reader.clone() else {
            return;
        };
        self.attention = ui::Attention::default();
        self.follow_waits(cx);
        self.lines = None;
        self.has_stood = false;
        self.history_room = ui::HistoryRoom::default();
        self.work().update(cx, |work, cx| work.follow(&chain, cx));
        self.lines = Some(Paged::new(
            move |reading, after| lines(reading.host(), chain.clone(), after),
            |view: &mut Now| view.lines.as_mut(),
            cx,
        ));
        cx.notify();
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
    let asked = host.query(programs_role::ask::Program(program)).await;
    let (_, entry) = asked.ok()?;
    let code = blob_get_id(&entry?.code);
    let carried = host.ask::<BlobManifest>(code).await.ok()??.view?;
    Some(carried.manifest?.name)
}

view::sentences!();
