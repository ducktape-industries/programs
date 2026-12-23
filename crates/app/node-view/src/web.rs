//! The public web's switch, for a reader who votes: whether a node here answers egress's `http`, and
//! the votes that turn it off, or on with what egress's running code asks halo for (README).
use abi::role::halo::Capability as Grant;
use egress_contract::{self as egress, Op, PageRequest, Servers};
use hosting_view::Row;
use programs_contract::Entry;
use valset_contract::Motion;
use view::prelude::*;

use crate::words;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Web {
    pub(crate) state: State,
    pub(crate) turn: Vec<Motion>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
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

pub(crate) async fn read(host: Host, live: Entry) -> Result<Web, Error> {
    let keys = host.query_all(serving).await?;
    let chosen = host.query(servers()).await?;
    let code = schedule_view::code_id(&live.code);
    let found = Found {
        served: !keys.is_empty(),
        named: chosen.is_some_and(|servers| servers != Servers::Nobody),
        row: hosting_view::row(&host, egress::PROGRAM, &code).await?,
    };
    Ok(found.web())
}

pub(crate) fn runs(roster: &[Entry]) -> Option<&Entry> {
    roster.iter().find(|entry| entry.program == egress::PROGRAM)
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
        let turn = match state {
            State::On | State::NeedsNode => vec![switched(Servers::Nobody)],
            State::Off => {
                let named = (!self.named).then(|| switched(Servers::Anyone));
                let rows = self.row.votes().into_iter();
                let rows = rows.map(|op| hosting_view::motion(&op));
                rows.chain(named).collect()
            }
            State::NeedsUpdate | State::PageTooOld => Vec::new(),
        };
        Web { state, turn }
    }
}

fn switched(servers: Servers) -> Motion {
    let op = Op::Servers {
        service: egress::HTTP.into(),
        servers,
    };
    Motion::Role {
        role: abi::role::EGRESS.into(),
        op: abi::encode(&op),
    }
}

pub(crate) fn motion_words(op: &[u8]) -> String {
    match abi::decode(op) {
        Ok(Op::Servers { service, servers }) => match (service == egress::HTTP, servers) {
            (true, Servers::Nobody) => words::WEB_TURNS_OFF.to_owned(),
            (true, Servers::Anyone) => words::WEB_TURNS_ON.to_owned(),
            _ => format!("Choose which nodes answer service {service}"),
        },
        Ok(Op::Endpoint {
            service,
            endpoint: None,
        }) => format!("Clear where service {service} is answered"),
        Ok(Op::Endpoint { service, .. }) => format!("Name where service {service} is answered"),
        _ => words::EGRESS_CHANGE.to_owned(),
    }
}
