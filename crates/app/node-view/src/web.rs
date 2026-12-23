//! The public web's switch, for a reader who votes: whether a node here answers egress's `http`, and
//! the votes that turn it off, or on with what egress's running code asks halo for (README).
use abi::role::halo::Capability as Grant;
use egress_contract::{self as egress, Endpoint, Op, PageRequest, Servers};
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
    let endpoint = egress::ask::Endpoint {
        service: egress::HTTP.into(),
    };
    let endpoint = host.query(endpoint).await?;
    let chosen = host.query(servers()).await?;
    let code = schedule_view::code_id(&live.code);
    let found = Found {
        served: !keys.is_empty(),
        named: endpoint.is_some() && chosen != Some(Servers::Nobody),
        row: hosting_view::row(&host, egress::PROGRAM, &code).await?,
    };
    Ok(found.web(&live))
}

pub(crate) fn runs(roster: &[Entry]) -> Option<&Entry> {
    roster.iter().find(|entry| entry.program == egress::PROGRAM)
}

impl Found {
    fn web(self, live: &Entry) -> Web {
        let offered = self.row.holds(Grant::Http);
        let offers = self.row.completed().holds(Grant::Http);
        let state = match (self.served, self.named && offered, offers) {
            (true, _, _) => State::On,
            (false, true, _) => State::NeedsNode,
            (false, false, true) => State::Off,
            (false, false, false) => State::NeedsUpdate,
        };
        let turn = match state {
            State::On | State::NeedsNode => vec![switched(None)],
            State::Off => {
                let named = (!self.named).then(|| switched(Some(answered_by(live))));
                let rows = self.row.lacks.iter().map(hosting_view::motion);
                rows.chain(named).collect()
            }
            State::NeedsUpdate => Vec::new(),
        };
        Web { state, turn }
    }
}

fn answered_by(live: &Entry) -> Endpoint {
    Endpoint {
        code: live.code,
        needs: vec![Grant::Http],
        base: None,
    }
}

fn switched(endpoint: Option<Endpoint>) -> Motion {
    let op = Op::Endpoint {
        service: egress::HTTP.into(),
        endpoint,
    };
    Motion::Role {
        role: abi::role::EGRESS.into(),
        op: abi::encode(&op),
    }
}

pub(crate) fn motion_words(op: &[u8]) -> String {
    let Ok(Op::Endpoint { service, endpoint }) = abi::decode(op) else {
        return words::EGRESS_CHANGE.to_owned();
    };
    match (service == egress::HTTP, endpoint) {
        (true, None) => words::WEB_TURNS_OFF.to_owned(),
        (true, Some(_)) => words::WEB_TURNS_ON.to_owned(),
        (false, None) => format!("Clear where service {service} is answered"),
        (false, Some(_)) => format!("Name where service {service} is answered"),
    }
}
