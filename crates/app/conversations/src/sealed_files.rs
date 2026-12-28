//! The files a sealed post attaches, as the network has them: chunks locked under keys the post holds.
//! From the time its author attached it to the post, a file is on a line of the account's under the name
//! the author gave it (`Op::KeepFile`), and from the post, which says that name, on a line of the
//! message's until its delete.
use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, Principal, QueryCtx, capacity, invalid, not_found,
    unexpected_reply,
};
use conversations_contract::PostedFile;
use files_contract::{CHUNK, CHUNK_SIZE};

use crate::state::{MESSAGE_IDS, seq_key};

type Chunks = [[u8; 32]];

fn of_message(root_key: &str, seq: u64) -> Vec<u8> {
    line(b's', &(seq_key(root_key), seq))
}

fn of_account(account: AccountNumber, kept_as: &str) -> Vec<u8> {
    line(b'k', &(account, kept_as))
}

fn line(of: u8, named: &impl borsh::BorshSerialize) -> Vec<u8> {
    [vec![of], abi::encode(named)].concat()
}

fn hold_on(ctx: &ExecCtx, line: &[u8], chunks: &Chunks) -> Result<(), Error> {
    ctx.blob_unread(CHUNK);
    for chunk in chunks {
        ctx.blob_hold_on(BlobId::Sha256(*chunk), [line, chunk].concat())?;
    }
    Ok(())
}

fn release(ctx: &ExecCtx, line: &[u8], chunks: &Chunks) {
    for chunk in chunks {
        ctx.blob_release_lines([line, chunk].concat());
    }
}

fn length(ctx: &QueryCtx, chunk: [u8; 32]) -> Result<u64, Error> {
    let named = || format!("blob {}", abi::hex(&chunk));
    let held = ctx.blob_stat(BlobId::Sha256(chunk));
    let held = held.ok_or_else(|| not_found(format!("the network holds no {}", named())))?;
    match held.kind == CHUNK && held.len <= CHUNK_SIZE {
        true => Ok(held.len),
        false => Err(invalid(format!(
            "{} is of kind {} and {} bytes: a file is attached in blobs of kind {CHUNK}, each of at most {CHUNK_SIZE}",
            named(),
            held.kind,
            held.len
        ))),
    }
}

fn limit(ctx: &QueryCtx) -> Result<Option<u64>, Error> {
    match ctx.query(files_contract::PROGRAM, &files_contract::Query::FileLimit)? {
        files_contract::Reply::FileLimit(limit) => Ok(limit),
        other => Err(unexpected_reply(
            files_contract::PROGRAM,
            "FileLimit",
            &other,
        )),
    }
}

fn fit<'a>(ctx: &QueryCtx, files: impl IntoIterator<Item = &'a Chunks>) -> Result<(), Error> {
    let most = limit(ctx)?;
    for chunks in files {
        let mut size = 0;
        for chunk in chunks {
            size += length(ctx, *chunk)?;
        }
        if let Some(most) = most.filter(|most| size > *most) {
            return Err(capacity(format!(
                "a file attached here is {size} bytes, and a new file holds at most {most} bytes on this network (files' FileLimit)"
            )));
        }
    }
    Ok(())
}

pub(crate) fn keep(ctx: &ExecCtx, kept_as: &str, chunks: &Chunks) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    crate::rules::id("kept_as", kept_as)?;
    fit(ctx, [chunks])?;
    hold_on(ctx, &of_account(account, kept_as), chunks)
}

pub(crate) fn drop_kept(ctx: &ExecCtx, kept_as: &str, chunks: &Chunks) -> Result<(), Error> {
    release(ctx, &of_account(ctx.sender_account()?, kept_as), chunks);
    Ok(())
}

pub(crate) fn may_attach(
    ctx: &QueryCtx,
    root_key: &str,
    files: &[PostedFile],
) -> Result<(), Error> {
    if crate::across::ends(ctx, root_key)?.is_some() {
        return Err(::program::wrong_state(format!(
            "{root_key} is with someone of another network, and a file does not cross to it yet: post the words alone"
        )));
    }
    fit(ctx, files.iter().map(|file| file.chunks.as_slice()))
}

pub(crate) fn attach(
    ctx: &ExecCtx,
    sender: &Principal,
    (root_key, message_id): (String, String),
    files: Vec<PostedFile>,
) -> Result<(), Error> {
    let written = MESSAGE_IDS.get(ctx, &message_id)?;
    let (_, seq) = written.ok_or_else(|| not_found(format!("{message_id} was not written")))?;
    let its_own = of_message(&root_key, seq);
    for PostedFile { chunks, kept_as } in files {
        hold_on(ctx, &its_own, &chunks)?;
        if let (Principal::Account(account), Some(kept_as)) = (sender, kept_as) {
            release(ctx, &of_account(*account, &kept_as), &chunks);
        }
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, root_key: &str, seq: u64) {
    ctx.blob_release_lines(of_message(root_key, seq));
}
