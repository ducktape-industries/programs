//! Now: the last thing each person and agent of the network did, a line an account, newest first,
//! read a page at a time as the reader scrolls and kept current (README).
use futures::StreamExt as _;
use futures::future::join_all;
use newest_view::{Did, Place};
use serde::{Deserialize, Serialize};
use view::faces::Portraits;
use view::host::Page;
use view::methods::{BlobManifest, ChainHeads, HostSession, HostShowing, HostTitle, Session};
use view::pictures::blob_get_id;
use view::prelude::*;
use view::{Entity, Paged};

#[cfg(test)]
mod tests;
mod ui;

const SHOWING: &str = "now";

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
    lines: Option<Paged<Line, Now>>,
    #[serde(skip)]
    now: Option<u64>,
    #[serde(skip)]
    portraits: Option<Entity<Portraits>>,
    #[serde(skip)]
    came: design::Arrivals<u64>,
    #[serde(skip)]
    newest: design::Moves<(), u64>,
}

impl View for Now {
    const NAME: &'static str = "Now";
    const DESCRIPTION: &'static str = "The last thing each person and agent on this network did, where and how long ago, newest first.";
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
        self.portraits = Some(cx.new(|_| Portraits::default()));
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

impl Now {
    fn seated(&mut self, session: Session, cx: &mut Context<Self>) {
        let reader = Some((session.chain_id.clone(), session.account));
        let the_same = session.chain_id.is_empty() | (self.reader == reader);
        if the_same {
            return;
        }
        (self.reader, self.lines) = (reader, None);
        let chain = session.chain_id;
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
            lines.iter().any(|line| line.did.at.is_some_and(aged))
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
        let (kept, next) = newest_view::page(&host, after).await?;
        let at_once = kept.len().max(1);
        let worded = newest_view::worded(&host, &chain, kept, at_once);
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
