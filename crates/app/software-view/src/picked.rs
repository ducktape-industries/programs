//! What only the picked app's pane shows, read once it is picked: whose each name is that adding it
//! would add, the part of it that runs on a node, whether its update can be undone, which roles it
//! comes to take from every linked network, and the checksums its codes came with (README).
use program::requires::StatedHalo;
use program::schema::judge::NoWayBack;
use releaser::Checksums;
use schedule_view::{Reader, Whose};
use view::prelude::*;

use crate::adding;
use crate::linked::EveryLink;
use crate::pack::Codes;
use crate::shelf::Shelf;
use crate::undo::{self, Undo};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picked {
    pub app: String,
    pub read: Result<Shown, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub adds: Vec<(String, Whose)>,
    pub on_a_computer: Option<OnAComputer>,
    pub undo: Option<Undo>,
    pub for_good: Option<NoWayBack>,
    pub every_link: EveryLink,
    pub checksums: Option<Checksums>,
}

/// The part of an app that runs on a computer: what its code states of itself there, and whether the vote
/// that lets it asks the reader too, whose own computer runs it with no yes to that yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnAComputer {
    pub states: StatedHalo,
    pub asks_the_reader: bool,
}

pub async fn read(host: Host, reader: Reader, shelf: Shelf, app: String) -> Result<Picked, Error> {
    let read = shown(&host, &reader, &shelf, &app).await;
    Ok(Picked {
        read: read.map_err(|refusal| design::sentence(&refusal)),
        app,
    })
}

async fn shown(host: &Host, reader: &Reader, shelf: &Shelf, app: &str) -> Result<Shown, Error> {
    let pack = &shelf.pack;
    let new = match pack.runs.contains_key(app) {
        true => Vec::new(),
        false => adding::to_add(pack, app),
    };
    let mut adds = Vec::new();
    for each in &new {
        adds.push((each.id.clone(), pack.whose(host, reader, each).await?));
    }
    let runs = pack.runs.get(app).map(|runs| runs.code.clone());
    let program = pack.offer(app).filter(|offer| !offer.view);
    let code = runs.or_else(|| program.map(|offer| offer.code.clone()));
    let on_a_computer = match code {
        Some(code) => on_a_computer(host, reader, app, &code).await?,
        None => None,
    };
    let mut codes = Codes::of(host);
    let for_good = match pack.offer(app) {
        Some(offer) => undo::is_for_good(&mut codes, pack, offer).await,
        None => None,
    };
    let updates = pack.offer(app).filter(|_| new.is_empty());
    let every_link = EveryLink::read(&mut codes, pack, updates.into_iter().chain(new)).await;
    let every_link = every_link.unwrap_or_default();
    Ok(Shown {
        adds,
        on_a_computer,
        undo: undo::shown(host, pack, app).await,
        for_good,
        every_link,
        checksums: checksums(host, shelf, app).await,
    })
}

async fn on_a_computer(
    host: &Host,
    reader: &Reader,
    app: &str,
    code: &str,
) -> Result<Option<OnAComputer>, Error> {
    let stated = computers_view::statement(host, code).await?;
    let Some(states) = stated.and_then(|stated| stated.halo) else {
        return Ok(None);
    };
    let row = computers_view::beside(host, app, Some(states.clone())).await?;
    let yes = match row.vote() {
        Some(permit) => computers_view::yes_where_it_runs(host, reader.account, permit).await?,
        None => Vec::new(),
    };
    Ok(Some(OnAComputer {
        states,
        asks_the_reader: !yes.is_empty(),
    }))
}

async fn checksums(host: &Host, shelf: &Shelf, app: &str) -> Option<Checksums> {
    let releaser = &shelf.channels.as_ref()?.releaser;
    let codes = shelf.codes(app).into_iter();
    let codes = codes.map(|(_, code)| code.to_owned()).collect();
    let read = releaser.checksums(host, codes).await;
    read.map_err(|refusal| {
        let why = design::sentence(&refusal);
        host.log(format!("no checksum was read: {why}"))
    })
    .ok()
}
