//! A whole request to a catalog endpoint reads only its halo's node, never a supplied URL.
#[cfg(test)]
mod tests;

use abi::role::halo::http::{Method, Response};
use abi::role::halo::{CATALOG, CatalogAsk, CatalogPage};
use egress_contract::{Delivery, Request, RequestRow};
use program::{Ctx, Error, invalid};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    after: Option<String>,
    limit: Option<u32>,
}

fn ask(bytes: &[u8]) -> Result<CatalogAsk, Error> {
    let page: Page = serde_json::from_slice(bytes).map_err(|error| invalid(error.to_string()))?;
    let limit = page.limit.unwrap_or(store::LISTED as u32);
    Ok(CatalogAsk {
        after: page.after,
        limit,
    })
}

fn response(node: &[u8], page: CatalogPage) -> Response {
    let offered: Vec<_> = page
        .offered
        .into_iter()
        .map(|entry| {
            json!({
                "id": entry.id,
                "title": entry.title,
                "summary": entry.summary,
                "needs": entry.needs,
            })
        })
        .collect();
    let answer = json!({"halo": abi::hex(node), "offered": offered, "next": page.next});
    Response {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: answer.to_string().into_bytes(),
    }
}

pub(crate) async fn read(ctx: &Ctx, row: &RequestRow) -> Result<Response, Error> {
    let Request::Http { head, body, .. } = &row.request else {
        return Err(invalid("expected an HTTP request"));
    };
    let whole = matches!(row.delivery, Delivery::Whole);
    let catalog = whole && head.method == Method::Post && head.target == "/";
    if !catalog {
        return Err(invalid("the catalog answers a whole POST /"));
    }
    let bytes = crate::sent::parts(ctx, body)?;
    let ask = ask(&bytes)?;
    let bytes = ctx.call_raw(CATALOG, abi::encode(&ask)).await?;
    let page = abi::decode(&bytes).map_err(program::kernel::error_from)?;
    Ok(response(&row.node, page))
}
