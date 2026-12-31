//! What is linked here and stands outside the network, a file at a service, an issue or any web page: one
//! thing for each address, however often it is linked. `address` says which addresses are one thing,
//! `host` how a host is written, `kept` what is kept of one, `linking` what is told of it by whoever links
//! it, `looked` how its service is read, `asked` what is answered of it, and `talked` how people talk at it.
mod address;
pub(crate) mod asked;
mod host;
pub(crate) mod kept;
pub(crate) mod linking;
pub(crate) mod looked;
mod talked;

use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::Open;
use outside_trait::{Address, Outside, Page, Tail, Thing};

use crate::{AccountNumber, Feeds};

impl Outside for Feeds {
    fn links(
        ctx: &ExecCtx,
        at: Address,
        by: AccountNumber,
        links: Vec<String>,
    ) -> Result<(), Error> {
        linking::links(ctx, at, by, links)
    }

    fn shows(
        ctx: &ExecCtx,
        address: String,
        page: Open<Page>,
        by: Option<AccountNumber>,
    ) -> Result<(), Error> {
        linking::shows(ctx, &address, page, by)
    }

    fn tails(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Tail>, Error> {
        Ok(addresses.iter().map(|one| asked::tail(ctx, one)).collect())
    }

    fn things(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<Open<Thing>>>, Error> {
        let card = |address: &String| Ok(asked::card(ctx, address)?.map(Open::from));
        addresses.iter().map(card).collect()
    }
}
