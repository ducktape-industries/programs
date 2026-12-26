//! The web app among the pack's updates: what the node's pack holds of it, what the network serves,
//! and its row (README).
use schedule_view::known;
use serde::{Deserialize, Serialize};
pub use valset_contract::web::KIND;
use view::methods::catalog::{CatalogAsk, Offered};
use view::methods::{ChainPacked, Method, refusal};
use view::prelude::*;

use crate::pack::Runs;

pub const ID: &str = "web";

/// The archive a vote would put up, none where the network serves the newest that is offered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Web {
    pub goes: Option<String>,
}

pub fn is(app: &Offered) -> bool {
    app.id == ID
}

pub async fn offered(host: &Host) -> Result<Option<Offered>, Error> {
    let hosted = host.hosted().await;
    if !hosted.is_some_and(|hosted| hosted.has(ChainPacked::KIND)) {
        return Ok(None);
    }
    let mut after = None;
    loop {
        let asked = CatalogAsk {
            after,
            limit: schedule_view::PAGE,
        };
        let page = match host.ask::<ChainPacked>(asked).await {
            Ok(page) => page,
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => return Ok(None),
            Err(refused) => return Err(refused),
        };
        let web = page.packed.into_iter().find(|held| held.kind == KIND);
        match (web, page.next) {
            (Some(web), _) => return Ok(Some(row(web.blob, web.len))),
            (None, Some(next)) => after = Some(next),
            (None, None) => return Ok(None),
        }
    }
}

pub fn row(code: String, code_len: u64) -> Offered {
    Offered {
        id: ID.to_owned(),
        title: "Web app".to_owned(),
        summary: "what this network shows in a browser".to_owned(),
        view: true,
        code,
        code_len,
        ..Offered::default()
    }
}

/// The archive the network serves, its code empty where no vote named one yet, and the one before it.
pub struct Served {
    pub runs: Runs,
    before: Option<String>,
}

impl Served {
    pub fn goes_up(&self, offered: &str, is_brought: bool) -> bool {
        let is_the_one_before = self.before.as_deref() == Some(offered);
        let goes_back = is_the_one_before && !is_brought;
        self.runs.code != offered && !goes_back
    }
}

/// None where valset is from before a vote could put a web app up.
pub async fn served(host: &Host) -> Result<Option<Served>, Error> {
    let web = known(host.query(valset_contract::ask::Web).await)?;
    let Some(web) = web else {
        return Ok(None);
    };
    let before = web.as_ref().and_then(|web| web.before.as_ref());
    let before = before.map(schedule_view::code_id);
    let code = web.map(|web| schedule_view::code_id(&web.archive));
    let runs = Runs {
        code: code.unwrap_or_default(),
        ..Runs::default()
    };
    Ok(Some(Served { runs, before }))
}
