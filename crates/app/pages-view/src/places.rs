//! Each place's pages by number and title, in id order. Which page sits under which is the
//! workspace's (`filed.rs`).
use pages_contract::{Place, Titled};
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Places {
    pub(crate) shared: Reread<Vec<Titled>>,
    pub(crate) home: Reread<Vec<Titled>>,
}

pub(crate) async fn titled(host: Host, place: Place) -> Result<Vec<Titled>, Error> {
    host.query_all(|after| pages_contract::ask::Titles {
        place: place.clone(),
        list: pages_contract::PageRequest {
            after,
            ..pages_contract::PageRequest::every()
        },
    })
    .await
}
