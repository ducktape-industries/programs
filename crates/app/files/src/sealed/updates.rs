//! A personal folder's changed entries in stamp order, alone or with what their files hold, and
//! replay-safe batches of sealed files.
use std::rc::Rc;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use abi::open::Open;
use store::Listing;

use crate::delivery::Admission;
use crate::folder::Folder;
use crate::objects::{At, Folders, file_at, read};
use crate::paths::{change_path, join};
use crate::sight::Sight;
use crate::state::{APPLIED, FOLDER_UPDATES, HEAD, TOUCHED};
use crate::{
    CHUNK_SIZE, Change, EntryInfo, Node, PageRequest, PageResponse, PageRows, PersonalContent,
    PersonalUpdate, WriteMode,
};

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

type Touched = (Vec<u8>, (u64, String));

fn touched(
    ctx: &QueryCtx,
    folder: &str,
    since: u64,
    page: &PageRequest,
) -> Result<(Listing, Vec<Touched>), Error> {
    super::personal::folder(ctx, folder)?;
    if Sight::of(ctx).hides_folder(folder)? {
        return Err(unauthorized("this account cannot read the folder"));
    }
    let prefix = FOLDER_UPDATES.key(&(folder.to_owned(),));
    let scope = PageRequest::scope_of(&(&prefix, since));
    let listing = page.listing(ctx, scope)?;
    let Some(first) = since.checked_add(1) else {
        return Ok((listing, Vec::new()));
    };
    let mut range = listing.scan_ahead(&prefix);
    let from = FOLDER_UPDATES.key(&(folder.to_owned(), first));
    range.start = range.start.max(from);
    let rows = FOLDER_UPDATES.scan(ctx, range)?.into_iter();
    let rows = rows.map(|(key, ())| (FOLDER_UPDATES.key(&key), (key.1, key.2)));
    Ok((listing, rows.collect()))
}

struct Children {
    folder: String,
    held: Rc<Folder>,
}

impl Children {
    fn of(ctx: &QueryCtx, folder: String) -> Result<Self, Error> {
        let head = HEAD
            .get(ctx)?
            .ok_or_else(|| wrong_state("folder has no snapshot"))?;
        let folders = Folders::of(ctx);
        let held = match folders.node(&head.root, &change_path(&folder)?, At::Head)? {
            Some(Node::Dir { tree, .. }) => folders.at(&tree, At::Head)?,
            _ => Rc::default(),
        };
        Ok(Self { folder, held })
    }

    fn node(&self, path: &str) -> Result<Option<Node>, Error> {
        match path.rsplit_once('/') {
            Some((folder, name)) if folder == self.folder => self.held.node(name),
            _ => Ok(None),
        }
    }

    fn entry(&self, ctx: &QueryCtx, path: &str) -> Result<Option<EntryInfo>, Error> {
        self.node(path)?
            .map(|node| crate::queries::info(ctx, path.to_owned(), node, At::Head))
            .transpose()
    }
}

pub(crate) fn since(
    ctx: &QueryCtx,
    path: &str,
    since: u64,
    page: PageRequest,
) -> Result<PageResponse<PersonalUpdate>, Error> {
    let folder = super::folder_of(path)?;
    let (listing, rows) = touched(ctx, &folder, since, &page)?;
    let children = Children::of(ctx, folder)?;
    listing.reply(rows).try_map(|(seq, path)| {
        let entry = children.entry(ctx, &path)?;
        Ok(PersonalUpdate { seq, path, entry })
    })
}

pub(crate) fn contents(
    ctx: &QueryCtx,
    path: &str,
    since: u64,
    page: PageRequest,
) -> Result<PageRows<Open<PersonalContent>>, Error> {
    let folder = super::folder_of(path)?;
    let (listing, rows) = touched(ctx, &folder, since, &page)?;
    let children = Children::of(ctx, folder)?;
    let mut rows = rows.into_iter().peekable();
    let (mut items, mut last, mut carried) = (Vec::new(), None, 0);
    while let Some((_, (_, path))) = rows.peek() {
        let first_chunk = match children.node(path)? {
            Some(Node::File { size, .. }) => size.min(CHUNK_SIZE),
            _ => 0,
        };
        carried += first_chunk;
        let is_past_a_bound = items.len() as u64 == listing.limit() || carried > CHUNK_SIZE;
        let is_full = is_past_a_bound && !items.is_empty();
        if is_full {
            break;
        }
        let Some((key, (seq, path))) = rows.next() else {
            break;
        };
        let entry = children.entry(ctx, &path)?;
        let bytes = match children.node(&path)? {
            Some(Node::File { file, .. }) => {
                read(ctx, &file_at(ctx, &file, At::Head)?, 0, first_chunk)?
            }
            _ => Vec::new(),
        };
        items.push(Open::from(PersonalContent {
            seq,
            path,
            entry,
            bytes,
        }));
        last = Some(key);
    }
    let resume_after = last.filter(|_| rows.peek().is_some());
    Ok(listing.page(items, resume_after).into())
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
