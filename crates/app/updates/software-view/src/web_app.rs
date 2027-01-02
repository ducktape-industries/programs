//! The web app among the pack's updates: what the node's pack holds of it, what the network serves,
//! and its row (README).
use node_wire::{CatalogAsk, tells};
use schedule_view::{Offered, code_id};
use serde::{Deserialize, Serialize};
use validators_role::Settings;
pub use validators_role::web::KIND;
use view::host;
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
    let mut after = None;
    loop {
        let asked = CatalogAsk {
            after,
            limit: schedule_view::PAGE,
        };
        let page = match host.ask::<Tells<tells::Pack>>(asked).await {
            Ok(page) => page,
            Err(refused) if host::stands(&refused) => return Ok(None),
            Err(refused) => return Err(refused),
        };
        let mut packed = page.packed.iter().filter_map(|held| held.read());
        let web = packed.find(|held| held.kind == KIND);
        match (web, page.next) {
            (Some(web), _) => return Ok(Some(row(code_id(&web.blob), web.len))),
            (None, Some(next)) => after = Some(next),
            (None, None) => return Ok(None),
        }
    }
}

pub fn row(code: String, code_len: u64) -> Offered {
    Offered {
        id: ID.to_owned(),
        title: say!(web_app).to_owned(),
        summary: say!(what_this_network_shows_in).to_owned(),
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

pub fn served(settings: &Settings) -> Served {
    let web = settings.web.as_ref();
    let code = web.map(|web| code_id(&web.archive));
    let before = web.and_then(|web| web.before.as_ref()).map(code_id);
    let runs = Runs {
        code: code.unwrap_or_default(),
        ..Runs::default()
    };
    Served { runs, before }
}
