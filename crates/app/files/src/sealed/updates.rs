//! A personal folder's changed entries in stamp order, and replay-safe batches of sealed files.
use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};

use crate::delivery::Admission;
use crate::objects::At;
use crate::paths::{change_path, join};
use crate::sight::Sight;
use crate::state::{APPLIED, FOLDER_UPDATES, HEAD, TOUCHED};
use crate::tree::node_at;
use crate::{Change, PageRequest, PageResponse, PersonalUpdate, WriteMode};

pub(crate) fn record(
    ctx: &ExecCtx,
    folder: &str,
    segments: &[String],
    seq: u64,
) -> Result<(), Error> {
    let Some((_, parent)) = segments.split_last() else {
        return Ok(());
    };
    if join(parent) != folder {
        return Ok(());
    }
    let path = join(segments);
    if let Some(old) = TOUCHED.get(ctx, &path)? {
        FOLDER_UPDATES.remove(ctx, &(folder.to_owned(), old, path.clone()));
    }
    FOLDER_UPDATES.put(ctx, &(folder.to_owned(), seq, path), &());
    Ok(())
}

pub(crate) fn since(
    ctx: &QueryCtx,
    path: &str,
    since: u64,
    page: PageRequest,
) -> Result<PageResponse<PersonalUpdate>, Error> {
    let folder = super::folder_of(path)?;
    super::personal::folder(ctx, &folder)?;
    if Sight::of(ctx).hides_folder(&folder)? {
        return Err(unauthorized("this account cannot read the folder"));
    }
    let prefix = FOLDER_UPDATES.key(&(folder.clone(),));
    let scope = PageRequest::scope_of(&(&prefix, since));
    let listing = page.listing(ctx, scope)?;
    let Some(first) = since.checked_add(1) else {
        return Ok(listing.page(Vec::new(), None));
    };
    let mut range = listing.scan_ahead(&prefix);
    range.start = range.start.max(FOLDER_UPDATES.key(&(folder, first)));
    let rows = FOLDER_UPDATES
        .scan(ctx, range)?
        .into_iter()
        .map(|(key, ())| (FOLDER_UPDATES.key(&key), (key.1, key.2)));
    let page = listing.reply(rows);
    let head = HEAD
        .get(ctx)?
        .ok_or_else(|| wrong_state("folder has no snapshot"))?;
    let mut items = Vec::with_capacity(page.items.len());
    for (seq, path) in page.items {
        let entry = node_at(ctx, &head.root, &change_path(&path)?, At::Head)?
            .map(|node| crate::queries::info(ctx, path.clone(), node, At::Head))
            .transpose()?;
        items.push(PersonalUpdate { seq, path, entry });
    }
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

pub(crate) fn applied(ctx: &QueryCtx, path: &str, device: Admission) -> Result<u64, Error> {
    let path = super::folder_of(path)?;
    Ok(APPLIED
        .get(ctx, &(path, device.signer, device.generation))?
        .unwrap_or_default())
}

pub(crate) fn publish(
    ctx: &ExecCtx,
    path: String,
    epoch: u64,
    sequence: u64,
    mode: WriteMode,
    changes: Vec<Change>,
) -> Result<(), Error> {
    let folder = super::folder_of(&path)?;
    let state = super::personal::folder(ctx, &folder)?;
    let device = super::personal::admitted(ctx, state.account)?;
    let receipt = (folder.clone(), device.signer, device.generation);
    let previous = APPLIED.get(ctx, &receipt)?.unwrap_or_default();
    if sequence <= previous {
        ctx.set_return_data(abi::encode(&previous));
        return Ok(());
    }
    if previous.checked_add(1) != Some(sequence) {
        return Err(wrong_state("a preceding batch is missing"));
    }
    if changes.is_empty() {
        return Err(invalid("no sealed files to publish"));
    }
    let mut writes = Vec::new();
    for change in changes {
        let Change::Put { path, .. } = &change else {
            return Err(invalid(
                "publish carries sealed files, including sealed deletion markers",
            ));
        };
        let canonical = join(&change_path(path)?);
        if canonical.rsplit_once('/').map(|(parent, _)| parent) != Some(folder.as_str()) {
            return Err(invalid("publish files immediately below the folder"));
        }
        let first = matches!(mode, WriteMode::Initial);
        let recorded = first && TOUCHED.has(ctx, &canonical);
        if !recorded {
            writes.push(change);
        }
    }
    if writes.is_empty() {
        super::personal::writer(ctx, &folder, &state, epoch)?;
    } else {
        let base = HEAD.get(ctx)?.map(|row| row.id);
        super::sealed_commit(
            ctx,
            ctx.sender()?,
            folder,
            epoch,
            base,
            String::new(),
            writes,
        )?;
    }
    APPLIED.put(ctx, &receipt, &sequence);
    ctx.set_return_data(abi::encode(&sequence));
    Ok(())
}
