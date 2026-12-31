//! What a view does with an address outside the network that somebody typed in it: once the network holds what
//! links it, the app reads the page there (`link.page`), and what that says of itself goes to the thing at the
//! address, for everyone. And what the card of a thing says under its title (README).
use std::collections::BTreeSet;

use abi::open::Open;
use futures::future::join_all;
use outside_trait::{ASKED_AT_ONCE, PICTURE, Page, Picture, THING, Thing, act, ask, is_an_address};
use store::standings::{Stage, Standing};
use view::Host;
use view::design;
use view::methods::{BlobBody, LinkPage, LinkedPage, NewBlob, PagePicture, PutBlobs};

#[cfg(test)]
mod tests;

/// Whether what somebody typed is one address of the web and nothing beside it.
pub fn is_typed(text: &str) -> bool {
    let text = text.trim();
    is_an_address(text) && !text.contains(char::is_whitespace)
}

/// Whether a link names a thing outside.
pub fn is_of_a_thing(link: &str) -> bool {
    let link = ducklink::Link::parse(link);
    link.is_ok_and(|link| link.tail.first().is_some_and(|step| step == THING))
}

/// Under the title of a thing's card: `place`, which is where it is, and how it stands there in a word.
pub fn under(place: String, standing: Option<&Standing>) -> String {
    match standing.map(|standing| &standing.stage) {
        Some(Stage::Unstarted { word } | Stage::Over { word, .. }) => format!("{place}, {word}"),
        Some(Stage::UnderWay | Stage::Waiting { .. }) | None => place,
    }
}

/// Shows at each of these addresses, which somebody typed here and the network links by now, what its page
/// says of itself, where the thing there waits for that.
pub async fn show(host: Host, typed: impl IntoIterator<Item = String>) {
    let typed: BTreeSet<String> = typed.into_iter().filter(|link| is_typed(link)).collect();
    let typed: Vec<String> = typed.into_iter().collect();
    let host = &host.unfelt();
    for addresses in typed.chunks(ASKED_AT_ONCE) {
        let addresses = addresses.to_vec();
        let things = ask::Things {
            addresses: addresses.clone(),
        };
        let Ok(things) = host.query(things).await else {
            return;
        };
        let waits = |thing: Option<Open<Thing>>| {
            let thing = thing.and_then(|thing| thing.read());
            thing.is_some_and(|thing| thing.wants_page)
        };
        let waiting = addresses.into_iter().zip(things);
        let waiting = waiting.filter_map(|(address, thing)| waits(thing).then_some(address));
        join_all(waiting.map(|address| show_one(host, address))).await;
    }
}

async fn show_one(host: &Host, address: String) {
    let read = host.ask::<LinkPage>(address.clone()).await;
    let Some(page) = read.ok().flatten() else {
        return;
    };
    let shows = act::Shows {
        address,
        page: Open::from(held(host, page).await),
        by: None,
    };
    if let Some(why) = design::failure(&host.send(shows).await) {
        host.log(format!("the page at an address is not shown: {why}"));
    }
}

/// A page as the network holds it, with its picture put up, and without one that does not go up.
pub async fn held(host: &Host, page: LinkedPage) -> Page {
    let picture = match page.picture {
        Some(picture) => put(host, picture).await,
        None => None,
    };
    Page {
        title: page.title,
        about: page.description,
        picture,
    }
}

async fn put(host: &Host, picture: PagePicture) -> Option<Picture> {
    let (width, height) = (picture.width, picture.height);
    let blob = NewBlob {
        kind: PICTURE.into(),
        body: BlobBody::Bytes(picture.jpeg),
    };
    let held = host.put(PutBlobs { blobs: vec![blob] }).await;
    let digest = held.ok()?.first().copied()?;
    Some(Picture {
        blob: outside_trait::BlobId::Sha256(digest),
        width,
        height,
    })
}
