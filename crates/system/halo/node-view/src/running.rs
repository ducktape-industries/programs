//! The page of one program: what it asks for on a computer, the computers that run it, and its switch on each of the
//! reader's (README). Every screen that sends a person to run something on a computer leads here
//! (`computers_view::runs_at`).
use computers_view::{Row, beside, statement, unnamed};
use halo_contract::{Permitted, ask::SlotsOf};
use programs_role::ask;
use schedule_view::code_id;
use view::prelude::*;

use crate::{Nodes, Pick};

#[derive(Default)]
pub(crate) struct Running {
    of: Option<String>,
    pub(crate) read: Reread<Option<Runs>>,
}

/// A program the network runs, under the title its code goes by on a computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Runs {
    pub(crate) title: String,
    /// None where nothing of it runs on a computer.
    pub(crate) part: Option<Part>,
}

/// What a program does on computers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    /// What it asks for there, as the network lets it once the vote on the rest of it passed.
    pub(crate) asks: Permitted,
    /// The network lets it run on computers.
    pub(crate) is_let: bool,
    pub(crate) runs_on: Vec<Vec<u8>>,
    /// More run it than `runs_on` names.
    pub(crate) more: bool,
}

impl Part {
    /// Why nobody is let run it from here, where this build has no word for something it asks for.
    pub(crate) fn unnamed(&self) -> Option<&'static str> {
        unnamed(&self.asks.grants.grants).or_else(|| unnamed(&self.asks.optional))
    }
}

/// None where the network runs no program of that name.
async fn read(host: Host, program: String) -> Result<Option<Runs>, Error> {
    let asked = ask::Names {
        names: vec![program.clone()],
        at_height: None,
    };
    let names = host.query(asked).await?;
    let name = names.first().and_then(|name| name.read());
    let Some(runs) = name.and_then(|name| name.program) else {
        return Ok(None);
    };
    let stated = statement(&host, &code_id(&runs.code)).await?;
    let stated = stated.unwrap_or_default();
    let title = stated.on_a_computer.map(|words| words.title);
    let title = title.unwrap_or_else(|| design::program_name(&program).to_owned());
    let row = beside(&host, &program, stated.halo).await?;
    let part = match row == Row::default() {
        true => None,
        false => Some(part(&host, program, &row).await?),
    };
    Ok(Some(Runs { title, part }))
}

async fn part(host: &Host, program: String, row: &Row) -> Result<Part, Error> {
    let slots = SlotsOf {
        program,
        after: None,
        limit: None,
    };
    let (_, slots, next) = host.query(slots).await?;
    Ok(Part {
        asks: row.completed(),
        is_let: row.stands.is_some(),
        runs_on: slots.into_iter().map(|slot| slot.node).collect(),
        more: next.is_some(),
    })
}

impl Nodes {
    pub(crate) fn look_at_what_runs(&mut self, cx: &mut Context<Self>) {
        let shown = match &self.pick {
            Pick::Running(program) if self.stands_open(cx) => Some(program.clone()),
            _ => None,
        };
        if shown == self.running.of {
            return;
        }
        self.running = Running {
            of: shown,
            ..Running::default()
        };
        self.read_what_runs(cx);
    }

    pub(crate) fn read_what_runs(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.running.of.clone() else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.running.read,
            move |_, reading| read(reading.host(), program),
            Self::read_what_runs,
        );
    }
}
