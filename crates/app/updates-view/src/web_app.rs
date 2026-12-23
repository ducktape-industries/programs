//! The web app among the pack's updates: what the node's pack holds of it, what the network serves,
//! and the vote that puts the pack's up (README).
use abi::BlobId;
use valset_contract::Motion;
use valset_contract::web::KIND;
use view::methods::catalog::{CatalogAsk, Offered, Packed};
use view::methods::{ChainPack, Method, refusal};
use view::prelude::*;

use crate::pack::Runs;

pub const ID: &str = "web";

pub fn is(app: &Offered) -> bool {
    app.id == ID
}

pub fn vote(archive: BlobId) -> valset_contract::Op {
    valset_contract::Op::Vote(Motion::Web { archive })
}

pub async fn offered(host: &Host) -> Result<Option<Offered>, Error> {
    let hosted = host.hosted().await;
    if !hosted.is_some_and(|hosted| hosted.has(ChainPack::KIND)) {
        return Ok(None);
    }
    let mut after = None;
    loop {
        let asked = CatalogAsk {
            after,
            limit: schedule_view::PAGE,
        };
        let page = match host.ask::<ChainPack>(asked).await {
            Ok(page) => page,
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => return Ok(None),
            Err(refused) => return Err(refused),
        };
        let web = page.packed.into_iter().find(|held| held.kind == KIND);
        match (web, page.next) {
            (Some(web), _) => return Ok(Some(offer(web))),
            (None, Some(next)) => after = Some(next),
            (None, None) => return Ok(None),
        }
    }
}

fn offer(web: Packed) -> Offered {
    Offered {
        id: ID.to_owned(),
        title: "Web app".to_owned(),
        summary: "what this network shows in a browser".to_owned(),
        view: true,
        code: web.blob,
        code_len: web.len,
        ..Offered::default()
    }
}

/// The archive the network serves, its code empty where no vote named one yet; none where this
/// network's valset is older than that vote.
pub async fn served(host: &Host) -> Result<Option<Runs>, Error> {
    let web = match host.query(valset_contract::ask::Web).await {
        Ok(web) => web,
        Err(refused) if refused.code == abi::reason::INVALID_INPUT => return Ok(None),
        Err(refused) => return Err(refused),
    };
    let code = web.map(|web| schedule_view::code_id(&web.archive));
    Ok(Some(Runs {
        code: code.unwrap_or_default(),
        params: Vec::new(),
    }))
}
