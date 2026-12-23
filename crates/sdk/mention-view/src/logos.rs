//! The logos of linked networks, read from this network's profile onto the names a view shows:
//! each person of another network wears the one theirs shows.
use std::future::Future;

use conversations_contract::view::Names;
use profile_contract::ask::LinkedLogos;
use profile_contract::{BlobId, LinkId, LinkedLogo};
use program::Error;

/// The names with each linked network's logo, or as they were where the profile answers none.
pub async fn pictured<L>(names: Names, logos: impl FnOnce(LinkedLogos) -> L) -> Names
where
    L: Future<Output = Result<Vec<(LinkId, Option<LinkedLogo>)>, Error>>,
{
    let links: Vec<LinkId> = names.links().into_iter().collect();
    if links.is_empty() {
        return names;
    }
    let Ok(told) = logos(LinkedLogos { links }).await else {
        return names;
    };
    let shown = (told.into_iter())
        .filter_map(|(link, logo)| Some((link, picture(logo?.shown?.blob)?)))
        .collect();
    names.with_logos(shown)
}

fn picture(blob: BlobId) -> Option<String> {
    match blob {
        BlobId::Sha256(id) => Some(format!("sha256:{}", abi::hex(&id))),
        BlobId::Sha1(_) => None,
    }
}
