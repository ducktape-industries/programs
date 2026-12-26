//! What only the picked app's pane shows, read once it is picked: whose each name is that adding it
//! would add, the part of it that runs on a node, whether its update can be undone, and the checksums
//! its codes came with (README).
use hosting_view::Hosted;
use program::schema::judge::NoWayBack;
use releaser::Checksums;
use schedule_view::{Reader, Whose};
use view::prelude::*;

use crate::adding;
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
    pub hosted: Option<Hosted>,
    pub undo: Option<Undo>,
    pub for_good: Option<NoWayBack>,
    pub checksums: Option<Checksums>,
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
    let mut adds = Vec::new();
    if !pack.runs.contains_key(app) {
        for each in adding::to_add(pack, app) {
            adds.push((each.id.clone(), pack.whose(host, reader, each).await?));
        }
    }
    let program = pack.offer(app).filter(|offer| !offer.view);
    let runs = pack.runs.get(app).map(|runs| runs.code.clone());
    let code = program.map(|offer| runs.unwrap_or_else(|| offer.code.clone()));
    let hosted = match code {
        Some(code) => {
            hosting_view::read(host.clone(), reader.clone(), app.to_owned(), code).await?
        }
        None => None,
    };
    let for_good = match pack.offer(app) {
        Some(offer) => undo::is_for_good(&mut Codes::of(host), pack, offer).await,
        None => None,
    };
    Ok(Shown {
        adds,
        hosted,
        undo: undo::shown(host, pack, app).await,
        for_good,
        checksums: checksums(host, shelf, app).await,
    })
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
