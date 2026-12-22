//! Updates: each running app's code beside the code it can update to, from this node's pack on a
//! network that runs no release, else from the channels release follows (README).
use std::collections::BTreeMap;

use programs_contract::{Contract as Programs, Op};
use release_contract::Contract as Release;
use schedule_view::{Reader, Way};
use serde::{Deserialize, Serialize};
use valset_contract::Contract as Valset;
use view::methods::catalog::Offered;
use view::methods::{BulkStep, ChainHeads, Changes, HostSession, Session, Submit};
use view::prelude::*;

pub mod channel;
pub mod pack;
mod ui;
mod web_app;

#[cfg(test)]
mod tests;

use channel::Channels;
use pack::{Checked, Next, Pack, Runs, Stands};

const CHANGED: &str = "What this network runs changed since the check. Check again.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Shelf {
    Pack(Pack),
    Channels(Channels),
}

impl Shelf {
    fn offered(&self) -> &[Offered] {
        match self {
            Shelf::Pack(pack) => &pack.offered,
            Shelf::Channels(channels) => &channels.offered,
        }
    }

    fn runs(&self) -> &BTreeMap<String, Runs> {
        match self {
            Shelf::Pack(pack) => &pack.runs,
            Shelf::Channels(channels) => &channels.runs,
        }
    }

    fn updates(&self) -> Vec<&str> {
        match self {
            Shelf::Pack(pack) => pack
                .offered
                .iter()
                .filter(|app| pack.runs.contains_key(&app.id))
                .filter(|app| pack.stands(&app.id) != Stands::Same)
                .map(|app| app.id.as_str())
                .collect(),
            Shelf::Channels(channels) => channels
                .updates
                .iter()
                .map(|update| update.app.as_str())
                .collect(),
        }
    }

    fn same(&self) -> Vec<&str> {
        let updates = self.updates();
        self.offered()
            .iter()
            .map(|app| app.id.as_str())
            .filter(|id| self.runs().contains_key(*id))
            .filter(|id| !updates.contains(id))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Checking,
    Updating,
    TakingBack,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Updates {
    shelf: Reread<Shelf>,
    selected: Option<String>,
    opened: bool,
    #[serde(skip)]
    reader: Reader,
    #[serde(skip)]
    checked: Option<Checked>,
    #[serde(skip)]
    busy: Option<Busy>,
    #[serde(skip)]
    problem: Vec<String>,
}

impl View for Updates {
    const NAME: &'static str = "Updates";
    const DESCRIPTION: &'static str =
        "The code each app runs beside the code it can update to, and updating it.";
    const ICON: &'static str = "icons/download.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<Programs>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("programs' changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<Valset>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("valset's changes", &refusal),
        })
        .detach();
        let follows = release_contract::ask::Follows {
            page: release_contract::PageRequest::every(),
        };
        let latest = release_contract::ask::Latest {
            asker: None,
            page: release_contract::PageRequest::every(),
        };
        cx.follow_reads::<Release>(&[&follows, &latest], |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("release's changes", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.head_moved(head.height, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

impl Updates {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.shelf,
            |view, cx| read_shelf(cx.host(), view.reader.clone()),
            Self::reread,
            |view, cx| {
                view.drop_a_stale_check();
                cx.notify();
            },
        );
    }

    fn head_moved(&mut self, height: u64, cx: &mut Context<Self>) {
        let next = self.pack().and_then(Pack::next_block);
        let has_passed = next.is_some_and(|at| height >= at);
        if has_passed {
            self.reread(cx);
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let reader = Reader::of(&session);
        if reader != self.reader {
            self.reader = reader;
            self.checked = None;
            self.reread(cx);
        }
    }

    fn pack(&self) -> Option<&Pack> {
        match self.shelf.ready()? {
            Shelf::Pack(pack) => Some(pack),
            Shelf::Channels(_) => None,
        }
    }

    fn drop_a_stale_check(&mut self) -> bool {
        let Some(checked) = &self.checked else {
            return false;
        };
        let stands = self.pack().is_some_and(|pack| pack.still_judged(checked));
        if !stands {
            self.checked = None;
        }
        !stands
    }

    fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.opened = true;
        self.problem.clear();
        self.selected = Some(id);
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        cx.notify();
    }

    fn check_all(&mut self, cx: &mut Context<Self>) {
        let Some(pack) = self.pack() else {
            return;
        };
        let asked = pack.outdated();
        let Some(first) = asked.first().cloned() else {
            return;
        };
        self.select(first, cx);
        self.check(asked, cx);
    }

    fn check(&mut self, asked: Vec<String>, cx: &mut Context<Self>) {
        let Some(pack) = self.pack().cloned() else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(Busy::Checking);
        self.checked = None;
        self.problem.clear();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move { pack::check(&host, &reader, &pack, &asked).await };
        cx.land(work, |view, answer: Result<Checked, Error>, cx| {
            view.busy = None;
            match answer {
                Ok(checked) => view.checked = Some(checked),
                Err(refusal) => view.problem = vec![design::sentence(&refusal)],
            }
            if view.drop_a_stale_check() {
                view.problem = vec![CHANGED.to_owned()];
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let (Some(pack), Some(checked)) = (self.pack(), self.checked.clone()) else {
            return;
        };
        let offered = pack.offered.clone();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_pack(&host, &reader, offered).await?;
            if !pack.still_judged(&checked) {
                return Ok(vec![CHANGED.to_owned()]);
            }
            match pack.next(&checked) {
                Next::Send { steps, web, .. } => Ok(send(&host, &pack, steps, web).await),
                Next::VoteWebApp(archive) => {
                    Ok(send(&host, &pack, Vec::new(), Some(archive)).await)
                }
                _ => Ok(Vec::new()),
            }
        };
        self.act(Busy::Updating, work, cx);
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some(pack) = self.pack() else {
            return;
        };
        let offered = pack.offered.clone();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_pack(&host, &reader, offered).await?;
            let steps = pack.take_back(&reader);
            Ok(send(&host, &pack, steps, None).await)
        };
        self.act(Busy::TakingBack, work, cx);
    }

    fn update_all(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let work = async move {
            let problem = channel::go_latest(&host).await?;
            Ok(problem.into_iter().collect())
        };
        self.act(Busy::Updating, work, cx);
    }

    fn act(
        &mut self,
        busy: Busy,
        work: impl Future<Output = Result<Vec<String>, Error>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(busy);
        self.problem.clear();
        cx.land(work, |view, answer: Result<Vec<String>, Error>, cx| {
            view.busy = None;
            view.problem = answer.unwrap_or_else(|refusal| vec![design::sentence(&refusal)]);
            cx.notify();
            view.reread(cx);
        })
        .detach();
        cx.notify();
    }
}

async fn send(
    host: &Host,
    pack: &Pack,
    mut steps: Vec<(Op, Way)>,
    web: Option<abi::BlobId>,
) -> Vec<String> {
    let web = web.map(web_app::vote);
    let go_as_one = steps.len() + usize::from(web.is_some()) > 1;
    if go_as_one {
        let step = |target: &str, body: Vec<u8>| BulkStep {
            target: target.to_owned(),
            body,
            fills: Vec::new(),
        };
        let web = web.map(|vote| step(valset_contract::PROGRAM, abi::encode(&vote)));
        let whole = step(updates_contract::PROGRAM, abi::encode(&pack.whole(&steps)));
        let beside = web.into_iter().chain([whole]).collect();
        return match schedule_view::send_as_one(host, &steps, beside).await {
            Ok(()) => Vec::new(),
            Err(undone) => pack.why_undone(&steps, undone),
        };
    }
    if let Some(vote) = web {
        let sent = host.ask::<Submit<Valset>>(vote).await;
        return design::failure(&sent).into_iter().collect();
    }
    let Some((op, way)) = steps.pop() else {
        return Vec::new();
    };
    let sent = schedule_view::send(host, op, way).await;
    sent.err().into_iter().collect()
}

async fn roster(host: &Host) -> Result<(u64, BTreeMap<String, Runs>), Error> {
    let (height, programs, views) = host.query(programs_contract::ask::Roster).await?;
    let programs = programs.into_iter().map(|entry| {
        let runs = Runs {
            code: schedule_view::code_id(&entry.code),
            params: entry.params,
        };
        (entry.program, runs)
    });
    let views = views.into_iter().map(|view| {
        let runs = Runs {
            code: schedule_view::code_id(&view.view),
            params: Vec::new(),
        };
        (view.name, runs)
    });
    Ok((height, programs.chain(views).collect()))
}

async fn read_pack(host: &Host, reader: &Reader, offered: Vec<Offered>) -> Result<Pack, Error> {
    let (height, runs) = roster(host).await?;
    pack::read(host, reader, height, offered, runs).await
}

async fn read_shelf(host: Host, reader: Reader) -> Result<Shelf, Error> {
    let offered = schedule_view::offered(&host).await?;
    let (height, runs) = roster(&host).await?;
    if runs.contains_key(release_contract::PROGRAM) {
        let channels = channel::read(&host, reader.account, offered, runs).await?;
        return Ok(Shelf::Channels(channels));
    }
    let web = web_app::offered(&host).await?;
    let offered = offered.into_iter().chain(web).collect();
    let pack = pack::read(&host, &reader, height, offered, runs).await?;
    Ok(Shelf::Pack(pack))
}

export_view!(Updates);
