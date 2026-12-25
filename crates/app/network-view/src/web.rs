//! The public web's switch: whether a node here answers egress's `http`, and the votes that turn it
//! off, or on with what egress's running code asks halo for (README).
use abi::role::halo::Capability as Grant;
use egress_contract::{self as egress, PageRequest, Servers};
use hosting_view::Row;
use valset_contract::Motion;
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Web {
    pub state: State,
    pub turn: Vec<Motion>,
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

fn serving(after: Option<Vec<u8>>) -> egress::ask::ServingPage {
    egress::ask::ServingPage {
        service: egress::HTTP.into(),
        page: PageRequest { after, limit: None },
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
    let keys = host.query_all(serving).await?;
    let chosen = host.query(servers()).await?;
    let code = schedule_view::code_id(&live.code);
    let found = Found {
        served: !keys.is_empty(),
        named: chosen.is_some_and(|servers| servers != Servers::Nobody),
        row: hosting_view::row(&host, egress::PROGRAM, &code).await?,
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
        Web {
            state,
            allows: rows.iter().filter_map(hosting_view::allows).collect(),
            turn: rows
                .iter()
                .map(hosting_view::motion)
                .chain(switches)
                .collect(),
        }
    }
}

fn switched(servers: Servers) -> Motion {
    let op = egress::Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    Motion::Role {
        role: abi::role::EGRESS.into(),
        op: abi::encode(&op),
    }
}
