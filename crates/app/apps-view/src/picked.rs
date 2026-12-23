//! What only the picked app's pane shows, read once it is picked: whose each name is that adding it
//! would add, and the part of it that runs on a node (README).
use hosting_view::Hosted;
use schedule_view::{Reader, Whose};
use view::prelude::*;

use crate::adding;
use crate::pack::Pack;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picked {
    pub app: String,
    pub read: Result<Shown, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub adds: Vec<(String, Whose)>,
    pub hosted: Option<Hosted>,
}

pub async fn read(host: Host, reader: Reader, pack: Pack, app: String) -> Result<Picked, Error> {
    let read = shown(&host, &reader, &pack, &app).await;
    Ok(Picked {
        read: read.map_err(|refusal| design::sentence(&refusal)),
        app,
    })
}

async fn shown(host: &Host, reader: &Reader, pack: &Pack, app: &str) -> Result<Shown, Error> {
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
    Ok(Shown { adds, hosted })
}
