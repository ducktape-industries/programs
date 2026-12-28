//! The reads and writes of pages in the pages program: a page's blocks and what landed on it since,
//! an edit's op and its frame, and its pictures, read from files and put there.
use conversations_contract::{Posting, Readers};
use files_contract::{BlobId, Change};
use pages_contract::{BlockEdit, PageId, Place};
use view::bulk;
use view::host::Ended;
use view::methods::{BulkStep, Bulked, Submit, Submitted, decode, encode};
use view::pictures::picture_in_chunks;
use view::prelude::*;

use crate::sync::{Sync, Tree};
use crate::words;

pub(crate) use view::pictures::Picture;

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

pub(crate) async fn say(host: Host, page: PageId, text: String) -> Result<Submitted, Error> {
    let message_id = format!("pages-{:016x}", random(host.clone()).await?);
    let resource = pages_contract::discussed::resource(page);
    let op = conversations_contract::Op::PostText {
        at: conversations_contract::Address::of(resource),
        message_id,
        text,
    };
    host.ask::<Submit<conversations_contract::Contract>>(op)
        .await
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
) -> Result<Option<BlobId>, String> {
    takes_pictures(&host, page).await?;
    commit(&host, None, message, put).await
}

pub(crate) async fn take_out(
    host: Host,
    base: BlobId,
    message: String,
    path: String,
) -> Result<Option<BlobId>, String> {
    commit(&host, Some(base), message, Change::Remove { path }).await
}

async fn commit(
    host: &Host,
    base: Option<BlobId>,
    message: String,
    change: Change,
) -> Result<Option<BlobId>, String> {
    let op = files_contract::Op::Commit {
        base,
        message,
        changes: vec![change],
    };
    let answer = host.ask::<Submit<files_contract::Contract>>(op).await;
    match host.ended(files_contract::PROGRAM, answer).await {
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
    let paths = vec![path];
    let entries = host.query(files_contract::ask::Entries { paths }).await?;
    let entry = entries.into_iter().flatten().next();
    let Some(files_contract::NodeRow::File { file, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let held = file_reads::whole(&host, &file).await?;
    picture_in_chunks(
        &host,
        &file_reads::blobs(&held),
        view::file_preview::Shows::default(),
    )
    .await
}
