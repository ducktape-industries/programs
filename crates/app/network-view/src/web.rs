//! The public web's switch: whether a node here answers egress's `http`, and the vote that turns it
//! off, or on with what egress's running code asks halo for (README).
use abi::role;
use abi::role::halo::Capability as Grant;
use egress_contract::{self as egress, PageRequest, Servers};
use hosting_view::Row;
use valset_contract::{Motion, Part};
use view::prelude::*;

use crate::votes::of_a_role;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Web {
    pub state: State,
    pub turn: Option<Turn>,
}

/// The vote that turns it, and what it lets egress do on the computers that run it, a line for each:
/// whoever approves the vote gives that too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub motion: Motion,
    pub allows: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    NeedsNode,
    Off,
    NeedsUpdate,
    PageTooOld,
}

struct Found {
    served: bool,
    named: bool,
    row: Row,
}

async fn is_served(host: &Host) -> Result<bool, Error> {
    let mut after = None;
    loop {
        let page = host.query(egress::ask::ServingPage {
            service: egress::HTTP.into(),
            page: PageRequest { after, limit: None },
        });
        let page = page.await?;
        let is_told = !page.items.is_empty() || page.next.is_none();
        if is_told {
            return Ok(!page.items.is_empty());
        }
        after = page.next;
    }
}

fn servers() -> egress::ask::Servers {
    egress::ask::Servers {
        service: egress::HTTP.into(),
    }
}

pub async fn read(host: Host) -> Result<Option<Web>, Error> {
    let live = programs_contract::ask::Program(egress::PROGRAM.to_owned());
    let (_, live) = host.query(live).await?;
    let Some(live) = live else {
        return Ok(None);
    };
    let code = schedule_view::code_id(&live.code);
    let (served, chosen, row) = futures::try_join!(
        is_served(&host),
        host.query(servers()),
        hosting_view::row(&host, egress::PROGRAM, &code),
    )?;
    let found = Found {
        served,
        named: chosen.is_some_and(|servers| servers != Servers::Nobody),
        row,
    };
    Ok(Some(found.web()))
}

impl Web {
    pub fn is_on(&self) -> bool {
        matches!(self.state, State::On | State::NeedsNode)
    }
}

impl Found {
    fn web(self) -> Web {
        let offered = self.row.holds(Grant::Http);
        let offers = self.row.completed().holds(Grant::Http);
        let sayable = self.row.unnamed().is_none();
        let state = match (self.served, self.named && offered, offers) {
            (true, _, _) => State::On,
            (false, true, _) => State::NeedsNode,
            (false, false, true) if sayable => State::Off,
            (false, false, true) => State::PageTooOld,
            (false, false, false) => State::NeedsUpdate,
        };
        let rows = match state {
            State::Off => self.row.votes(),
            _ => Vec::new(),
        };
        let switches = match state {
            State::On | State::NeedsNode => Some(switched(Servers::Nobody)),
            State::Off if !self.named => Some(switched(Servers::Anyone)),
            State::Off | State::NeedsUpdate | State::PageTooOld => None,
        };
        let allowed = rows
            .iter()
            .map(|row| of_a_role(role::HALO, abi::encode(row)));
        let allows = rows.iter().filter_map(halo_contract::allows);
        let allows = allows.map(|allows| format!("{allows}."));
        let motion = updating::motion_of(allowed.chain(switches).collect());
        Web {
            state,
            turn: motion.map(|motion| Turn {
                motion,
                allows: allows.collect(),
            }),
        }
    }
}

fn switched(servers: Servers) -> Part {
    let op = egress::Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    of_a_role(role::EGRESS, abi::encode(&op))
}
