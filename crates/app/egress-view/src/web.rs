//! Whether a node here answers egress's `http`, and the vote that turns it off, or on with what egress's running code asks
//! halo for.
use abi::role;
use computers_view::{Row, holds};
use egress_contract::{self as egress, PageRequest, Servers};
use halo_role::Capability::Http;
use validators_role::{Motion, Part};
use view::prelude::*;
use vote_view::open::{self, of_a_role};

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
    let live = programs_role::ask::Program(egress::PROGRAM.to_owned());
    let (_, live) = host.query(live).await?;
    let Some(live) = live else {
        return Ok(None);
    };
    let code = schedule_view::code_id(&live.code);
    let (served, chosen, row) = futures::try_join!(
        is_served(&host),
        host.query(servers()),
        computers_view::row(&host, egress::PROGRAM, &code),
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
        let offered = self.row.holds(Http);
        let offers = holds(&self.row.completed(), Http);
        let sayable = self.row.unnamed().is_none();
        let state = match (self.served, self.named && offered, offers) {
            (true, _, _) => State::On,
            (false, true, _) => State::NeedsNode,
            (false, false, true) if sayable => State::Off,
            (false, false, true) => State::PageTooOld,
            (false, false, false) => State::NeedsUpdate,
        };
        let lets_it = self.row.vote().filter(|_| state == State::Off);
        let switches = match state {
            State::On | State::NeedsNode => Some(switched(Servers::Nobody)),
            State::Off if !self.named => Some(switched(Servers::Anyone)),
            State::Off | State::NeedsUpdate | State::PageTooOld => None,
        };
        let allows = lets_it.and_then(halo_role::allows).unwrap_or_default();
        let allows = allows.into_iter().map(|allows| format!("{allows}."));
        let lets_it = lets_it.map(|op| of_a_role(role::HALO, abi::encode(op)));
        let motion = updating::motion_of(lets_it.into_iter().chain(switches).collect());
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

/// Whether an op of egress turns the public web on or off, none where it does neither.
fn turns_the_web(op: &[u8]) -> Option<bool> {
    let op = abi::decode::<egress::Op>(op).ok()?;
    match op {
        egress::Op::Servers { service, servers } if service == egress::HTTP => {
            Some(servers != Servers::Nobody)
        }
        _ => None,
    }
}

/// The heading of an open vote that turns the switch, none for one that does nothing to it. It names what is
/// asked and never how the switch stands, which the vote has not changed.
pub fn says(web: &Web, vote: &open::Vote) -> Option<String> {
    let motions = vote.motions();
    let turned = motions.iter().find_map(|motion| match motion {
        Motion::Role { role, op } if role == role::EGRESS => turns_the_web(op),
        _ => None,
    });
    let turn = web.turn.as_ref().map(|turn| abi::encode(&turn.motion));
    let is_this_turn = turn.as_ref() == Some(&vote.motion);
    let turned = turned.or(is_this_turn.then_some(!web.is_on()))?;
    let title = match turned {
        true => say!(request_to_turn_web_access_on),
        false => say!(request_to_turn_web_access_off),
    };
    Some(match motions.len() {
        ..=1 => title.to_owned(),
        many => say!(
            title_with_more,
            title,
            more = say!(other_changes, more = many - 1)
        ),
    })
}
