//! Compute: each offer resources holds, kind by kind, with its slots, what it holds, its last beat
//! and the runs it holds with who asked, re-read whenever resources writes.
use resources::{
    AssignState, Assignment, OfferId, OfferState, OfferView, Outcome, PageRequest, Reach, Resources,
};
use serde::{Deserialize, Serialize};
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;

pub const PAGE: u64 = 20;

#[derive(Serialize, Deserialize)]
pub struct Compute {
    board: Reread<Board>,
    shown: u64,
}

impl Default for Compute {
    fn default() -> Self {
        Compute {
            board: Reread::default(),
            shown: PAGE,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub height: u64,
    pub kinds: Vec<Kind>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    pub name: String,
    pub offers: Vec<Offer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub provider: u64,
    pub name: String,
    pub tag: String,
    pub reach: String,
    pub slots: u64,
    pub busy: u64,
    pub state: String,
    pub beat: Option<u64>,
    pub admitted: bool,
    pub runs: Vec<Run>,
    pub more_runs: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub request: u64,
    pub attempt: u32,
    pub state: String,
    pub by: Option<u64>,
    pub since: u64,
}

impl View for Compute {
    const NAME: &'static str = "Compute";
    const DESCRIPTION: &'static str =
        "Each compute offer still offered, its slots and beat, and the runs it holds.";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];
    const MIN_WINDOW_WIDTH: u32 = 320;

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<Resources>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("resources' changes", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

impl Compute {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.board,
            |view, cx| read_board(cx.host(), view.shown),
            Self::reread,
        );
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        self.shown += PAGE;
        cx.notify();
        self.reread(cx);
    }
}

fn first(limit: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(limit),
    }
}

async fn read_board(host: Host, limit: u64) -> Result<Board, Error> {
    let kinds = host
        .query(resources::ask::Kinds { page: first(limit) })
        .await?;
    let mut board = Board {
        height: kinds.height,
        more: kinds.next.is_some(),
        ..Board::default()
    };
    for kind in kinds.items {
        let asked = resources::ask::Offers {
            kind: kind.name.clone(),
            page: first(limit),
        };
        let offers = host.query(asked).await?;
        board.more |= offers.next.is_some();
        let mut shown = Kind {
            name: kind.name,
            offers: Vec::new(),
        };
        for seen in offers.items {
            if matches!(seen.offer.state, OfferState::Gone) {
                continue;
            }
            shown.offers.push(read_offer(&host, seen, limit).await?);
        }
        if !shown.offers.is_empty() {
            board.kinds.push(shown);
        }
    }
    Ok(board)
}

fn offer_state(state: OfferState) -> &'static str {
    match state {
        OfferState::Ready => "ready",
        OfferState::Missed => "missed",
        OfferState::Lapsed => "lapsed",
        OfferState::Draining => "draining",
        OfferState::Gone => "gone",
    }
}

fn run_state(state: AssignState) -> &'static str {
    match state {
        AssignState::Assigned => "assigned",
        AssignState::Claimed => "claimed",
        AssignState::Stopping => "stopping",
        AssignState::Ended(Outcome::Passed) => "passed",
        AssignState::Ended(Outcome::Failed) => "failed",
        AssignState::Ended(Outcome::Errored) => "errored",
        AssignState::Ended(Outcome::Cancelled) => "cancelled",
        AssignState::Declined => "declined",
        AssignState::Missed => "missed",
        AssignState::Lost => "lost",
    }
}

fn reached(reach: &Reach) -> String {
    match reach {
        Reach::Egress { service, .. } => service.clone(),
        Reach::Fleet { machine } => format!("fleet {machine}"),
        Reach::Direct => "direct".to_owned(),
    }
}

async fn read_offer(host: &Host, seen: OfferView, limit: u64) -> Result<Offer, Error> {
    let row = seen.offer;
    let id = OfferId {
        provider: row.provider,
        name: row.offer.name.clone(),
    };
    let holds = resources::ask::Holds {
        offer: id,
        page: first(limit),
    };
    let held = host.query(holds).await?;
    let mut runs = Vec::new();
    for assignment in held.items {
        runs.push(read_run(host, assignment).await?);
    }
    Ok(Offer {
        provider: row.provider,
        tag: resources::tag_of(row.provider, &row.offer.name),
        reach: reached(&row.offer.reach),
        name: row.offer.name,
        slots: row.offer.capacity,
        busy: row.busy,
        state: offer_state(row.state).to_owned(),
        beat: seen.beat.map(|beat| beat.height),
        admitted: seen.admitted,
        runs,
        more_runs: held.next.is_some(),
    })
}

async fn read_run(host: &Host, held: Assignment) -> Result<Run, Error> {
    let asked = host
        .query(resources::ask::Request { id: held.request })
        .await?;
    Ok(Run {
        request: held.request,
        attempt: held.attempt,
        state: run_state(held.state).to_owned(),
        by: asked.map(|view| view.request.by),
        since: held.height,
    })
}

export_view!(Compute);
