//! The reads and writes of pages in the pages program: a page's blocks and what landed on it since,
//! an edit's op and its frame, and its pictures, read from files and put there.
use files_trait::{Change, Commit, Snapshot};
use messaging_trait::{Address, Post, Said};
use pages_contract::{BlockEdit, PageId, Place};
use resource_trait::{Posting, Readers};
use view::bulk;
use view::host::Ended;
use view::methods::{BulkStep, Bulked, Submit, Submitted, decode, encode};
use view::pictures::picture_in_chunks;
use view::prelude::*;

use crate::sync::{Sync, Tree};
use crate::words;

pub(crate) use view::pictures::Picture;

pub(crate) async fn block_stands(host: Host, at: Address) -> Result<bool, Error> {
    let called = pages_contract::ask::PartLabel {
        kind: at.resource.kind,
        id: at.resource.id,
        anchor: at.anchor,
    };
    Ok(host.query(called).await?.is_some())
}

pub(crate) async fn open(
    host: Host,
    page: PageId,
) -> Result<Option<(pages_contract::Page, Sync)>, Error> {
    let Some(row) = host.query(pages_contract::ask::Page { page }).await? else {
        return Ok(None);
    };
    let blocks = host
        .query_all(|list| pages_contract::ask::Blocks { page, list })
        .await?;
    let sync = Sync::of(page, row.seq, Tree::of(blocks));
    Ok(Some((row, sync)))
}

pub(crate) async fn since(
    host: Host,
    page: PageId,
    after: u64,
) -> Result<pages_contract::Since, Error> {
    host.query(pages_contract::ask::Since {
        page,
        after,
        limit: None,
    })
    .await
}

pub(crate) async fn make(host: Host, page: PageId, place: Place) -> Result<Submitted, Error> {
    let op = pages_contract::Op::CreatePage {
        page,
        place,
        parent: None,
        title: String::new(),
    };
    host.ask::<Submit<pages_contract::Contract>>(op).await
}

/// Says `text` on the page itself, as whoever reads it would type it there.
pub(crate) async fn say(host: Host, page: PageId, text: String) -> Ended {
    let drawn = match random(host.clone()).await {
        Ok(drawn) => drawn,
        Err(refusal) => return Ended::Unsent(refusal),
    };
    let post = Post {
        at: Address::of(pages_contract::discussed::resource(page)),
        message_id: format!("pages-{drawn:016x}"),
        said: Said::typed(&text),
        author: None,
    };
    host.act(messaging_trait::act::Post(post)).await
}

/// Whether `page` stands and may take a picture: files hands one to whoever asks, so only a page
/// anyone reads.
pub(crate) async fn takes_pictures(host: &Host, page: PageId) -> Result<(), String> {
    match host.query(who_reads(page)).await {
        Ok(Some(access)) if access.posting == Posting::Closed => Err(words::GONE.to_owned()),
        Ok(Some(access)) if access.readers == Readers::Anyone => Ok(()),
        Ok(Some(_)) => Err(words::NO_PICTURE_HERE.to_owned()),
        Ok(None) => Err(words::GONE.to_owned()),
        Err(refusal) => Err(design::sentence(&refusal)),
    }
}

pub(crate) fn who_reads(page: PageId) -> pages_contract::ask::Discussable {
    pages_contract::ask::Discussable {
        kind: pages_contract::discussed::PAGE.to_owned(),
        id: page.to_string(),
    }
}

/// Puts a picture of `page` in files, unless the page has come to be kept from others since it was
/// put in its place. Answers the snapshot it stands from.
pub(crate) async fn file_picture(
    host: Host,
    page: PageId,
    message: String,
    put: Change,
) -> Result<Option<Snapshot>, String> {
    takes_pictures(&host, page).await?;
    commit(&host, None, message, put).await
}

pub(crate) async fn take_out(
    host: Host,
    base: Snapshot,
    message: String,
    path: String,
) -> Result<Option<Snapshot>, String> {
    commit(&host, Some(base), message, Change::Remove { path }).await
}

async fn commit(
    host: &Host,
    base: Option<Snapshot>,
    message: String,
    change: Change,
) -> Result<Option<Snapshot>, String> {
    let commit = files_trait::act::Commit(Commit {
        base,
        message,
        changes: vec![change],
    });
    match host.act(commit).await {
        Ended::Applied(snapshot) => Ok(decode(&snapshot).ok()),
        ended => Err(words::not_done(&ended).unwrap_or_default()),
    }
}

pub(crate) async fn remove(host: Host, page: PageId) -> Result<Submitted, Error> {
    host.ask::<Submit<pages_contract::Contract>>(pages_contract::Op::RemovePage { page })
        .await
}

pub(crate) async fn bring_back(host: Host, page: PageId) -> Result<Submitted, Error> {
    host.ask::<Submit<pages_contract::Contract>>(pages_contract::Op::BringBack { page })
        .await
}

pub(crate) async fn edit(
    host: Host,
    page: PageId,
    tag: u64,
    edits: Vec<BlockEdit>,
    makes: Vec<pages_contract::Op>,
) -> Result<Submitted, Error> {
    let edit = pages_contract::Op::Edit { page, tag, edits };
    if makes.is_empty() {
        return host.ask::<Submit<pages_contract::Contract>>(edit).await;
    }
    let steps = makes.iter().chain([&edit]).map(|op| BulkStep {
        target: pages_contract::PROGRAM.to_owned(),
        body: encode(op),
        fills: Vec::new(),
    });
    match bulk::send(&host.past(bulk::is_not_run_here), steps.collect()).await {
        Err(refusal) if bulk::is_not_run_here(&refusal) => in_turn(&host, makes, edit).await,
        answered => answered.map(Bulked::submitted),
    }
}

async fn in_turn(
    host: &Host,
    makes: Vec<pages_contract::Op>,
    edit: pages_contract::Op,
) -> Result<Submitted, Error> {
    let making = host.past(is_made_already);
    for make in makes {
        match making.ask::<Submit<pages_contract::Contract>>(make).await? {
            Submitted::Applied { .. } => {}
            Submitted::Refused { refusal, .. } if is_made_already(&refusal) => {}
            stopped => return Ok(stopped),
        }
    }
    host.ask::<Submit<pages_contract::Contract>>(edit).await
}

fn is_made_already(refusal: &Error) -> bool {
    refusal.code == abi::reason::ALREADY_EXISTS
}

pub(crate) async fn random(host: Host) -> Result<u64, Error> {
    let bytes = host.ask::<view::methods::HostRandom>(8).await?;
    let mut word = [0u8; 8];
    for (at, byte) in bytes.into_iter().take(8).enumerate() {
        word[at] = byte;
    }
    Ok(u64::from_le_bytes(word))
}

pub(crate) async fn picture(host: Host, path: String) -> Result<Option<Picture>, Error> {
    let Some(file) = file_reads::at(&host, &path).await? else {
        return Ok(None);
    };
    let blobs = file_reads::whole(&host, &file).await?.blobs();
    picture_in_chunks(&host, &blobs, view::file_preview::Shows::default()).await
}
