//! The program: a query works a canvas's new file out, and an op asks that query outside the block,
//! has files keep what it answers and remembers how to take it back.
use ::program::implements::Implements;
use ::program::requires::Requires;
use ::program::schema::{Calls, Table};
use ::program::tools::Tools;
use ::program::{
    AccountNumber, Awaiting, BlobId, Ctx, Error, Program, QueryCtx, code, corrupt, invalid,
    not_found, unauthorized, unexpected_reply, wrong_state,
};
use files_trait::{
    Change, Commit, EntryInfo, Node, Stood, item, put_blobs, read_here, stood, way_up,
};
use ownership_role::{Of, Party};
use store::PageRequest;

use crate::seen::Seen;
use crate::state::{EDITS, Kept, LANDED, TABLES, keep, line, numbered, taken_back};
use crate::work::{self, Worked};
use crate::{Asked, Drawing, Drawn, Edit, Op, PROGRAM, PageResponse, Query, Reply, Stands, Work};

const DRAWN: &[u8] = b"drawn/";

pub struct Canvas;

impl Program for Canvas {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const TABLES: &'static [Table] = TABLES;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[files_trait::NAME, abi::role::OWNERSHIP],
        halo: None,
    };

    const IMPLEMENTS: Option<Implements> = Some(::program::implements!(Canvas: resource_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Look {
                canvas,
                node,
                deep,
                page,
            } => look(
                ctx,
                &canvas,
                node.as_deref(),
                deep,
                page.unwrap_or_default(),
            )
            .map(Reply::Look),
            Query::Cover { canvas, on } => cover(ctx, &canvas, on).map(Reply::Cover),
            Query::Edits { canvas, page } => edits(ctx, &canvas, &page).map(Reply::Edits),
            Query::Work { asked } => work(ctx, &asked).map(Reply::Work),
        }
    }
}

impl Awaiting for Canvas {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        let by = ctx.sender_account()?;
        let drawn = match op {
            Op::Draw(drawing) => draw(&ctx, by, drawing).await?,
            Op::TakeBack { edit } => take_back(&ctx, by, edit).await?,
        };
        ctx.set_return_data(abi::encode(&drawn));
        Ok(())
    }
}

fn file_id(entry: Option<&EntryInfo>) -> Result<Option<BlobId>, Error> {
    match entry {
        None => Ok(None),
        Some(EntryInfo {
            node: Node::File { file, .. },
            ..
        }) => Ok(Some(*file)),
        Some(entry) => Err(invalid(format!("{} is not a file", entry.path))),
    }
}

/// The id of the file itself, not the snapshot that also changes with unrelated writes.
fn file(ctx: &QueryCtx, path: &str) -> Result<Option<(BlobId, Vec<u8>)>, Error> {
    let Stood { snapshot, entry } = stood(ctx, path, None)?;
    let Some(id) = file_id(entry.as_ref())? else {
        return Ok(None);
    };
    let (_, bytes) = read_here(ctx, path, snapshot)?;
    Ok(Some((id, bytes)))
}

fn canvas_file(ctx: &QueryCtx, canvas: &str) -> Result<Option<(BlobId, Vec<u8>)>, Error> {
    names_a_canvas(canvas)?;
    file(ctx, canvas)
}

fn nothing_at(canvas: &str) -> Error {
    not_found(format!("there is no canvas at {canvas}"))
}

fn look(
    ctx: &QueryCtx,
    canvas: &str,
    node: Option<&str>,
    deep: Option<u32>,
    page: PageRequest,
) -> Result<Stands, Error> {
    let (id, file) = canvas_file(ctx, canvas)?.ok_or_else(|| nothing_at(canvas))?;
    let scope = PageRequest::scope_of(&("look", canvas, id, node, deep));
    let listing = page.listing(ctx, scope)?;
    let lines = work::look(&Seen::of(work::read(canvas, &file)?), node, deep)?;
    let page = listing.slice(&lines)?;
    Ok(Stands {
        lines: page.items.join("\n"),
        next: page.next,
    })
}

fn cover(ctx: &QueryCtx, canvas: &str, on: Option<BlobId>) -> Result<Option<Vec<u8>>, Error> {
    let (id, file) = canvas_file(ctx, canvas)?.ok_or_else(|| nothing_at(canvas))?;
    if on.is_some_and(|listed| listed != id) {
        return Err(wrong_state(format!("{canvas} changed since it was listed")));
    }
    work::cover(canvas, &file)
}

pub(crate) fn edits(
    ctx: &QueryCtx,
    canvas: &str,
    page: &PageRequest,
) -> Result<PageResponse<Edit>, Error> {
    let rows = LANDED.range_of(ctx, &canvas.to_owned(), page)?;
    rows.try_map(|(_, newest)| Ok(row(ctx, !newest)?.edit))
}

fn row(ctx: &QueryCtx, edit: u64) -> Result<Kept, Error> {
    EDITS
        .get(ctx, &edit)?
        .ok_or_else(|| not_found(format!("no draw numbered {edit} on record")))
}

/// An edit that can be taken back.
fn kept(ctx: &QueryCtx, edit: u64) -> Result<Kept, Error> {
    let kept = row(ctx, edit)?;
    match kept.edit.taken_back {
        Some(by) => Err(wrong_state(format!(
            "edit {edit} was taken back already, by account {by}"
        ))),
        None => Ok(kept),
    }
}

fn work(ctx: &QueryCtx, asked: &Asked) -> Result<Work, Error> {
    let (on, worked) = match asked {
        Asked::Draw { drawing, stem } => {
            let canvas = canvas_file(ctx, &drawing.canvas)?;
            let on = canvas.as_ref().map(|(id, _)| *id);
            let bytes = canvas.as_ref().map(|(_, file)| file.as_slice());
            let reads = |path: &str| {
                let read = file(ctx, path)?;
                let read = read.ok_or_else(|| not_found(format!("there is no file at {path}")))?;
                Ok(read.1)
            };
            (on, work::draw(bytes, drawing, stem, &reads)?)
        }
        Asked::TakeBack { edit } => {
            let kept = kept(ctx, *edit)?;
            let canvas = &kept.edit.canvas;
            let (on, file) = canvas_file(ctx, canvas)?.ok_or_else(|| nothing_at(canvas))?;
            let back = ctx.blob_get(kept.back).ok_or_else(|| {
                corrupt(
                    EDITS.prefix(),
                    &edit.to_be_bytes(),
                    "what takes it back is not held",
                )
            })?;
            (Some(on), work::take_back(canvas, &file, &back.body)?)
        }
    };
    let Worked {
        file,
        nodes,
        frame,
        stands,
        faults,
        back,
    } = worked;
    Ok(Work {
        on,
        file,
        nodes,
        frame,
        stands,
        faults,
        back,
    })
}

fn names_a_canvas(canvas: &str) -> Result<(), Error> {
    let ending = format!(".{}", canvas_files::EXTENSION);
    match canvas.ends_with(&ending) {
        true => Ok(()),
        false => Err(invalid(format!(
            "canvas is the files path of a canvas, which ends in {ending}, such as /shared/design/till{ending}"
        ))),
    }
}

/// What the ids of the nodes one draw makes begin with, on whatever network the canvas goes to.
fn stem(ctx: &Ctx, number: u64) -> String {
    let env = ctx.env();
    let told = abi::encode(&(&env.chain_id, &env.program, number));
    format!("d{}", &abi::hex(&ctx.sha256(told))[..10])
}

async fn draw(ctx: &Ctx, by: AccountNumber, drawing: Drawing) -> Result<Drawn, Error> {
    names_a_canvas(&drawing.canvas)?;
    let number = numbered(ctx)?;
    let said = drawing.said.clone();
    let message = format!(
        "{} (account {by})",
        said.as_deref().unwrap_or("drawn on the canvas")
    );
    let path = drawing.canvas.clone();
    let asked = Asked::Draw {
        stem: stem(ctx, number),
        drawing,
    };
    let Landed {
        canvas,
        work,
        is_another,
    } = lands(ctx, by, &path, asked, message, number).await?;
    let link = link(ctx, &canvas, work.frame.as_deref());
    let edit = if is_another {
        let number = numbered(ctx)?;
        let edit = Edit {
            edit: number,
            canvas,
            by,
            at: ctx.env().time,
            said,
            nodes: work.nodes,
            taken_back: None,
        };
        keep(ctx, edit, work.back)?;
        Some(number)
    } else {
        None
    };
    Ok(Drawn {
        edit,
        link,
        stands: work.stands,
        faults: work.faults,
    })
}

async fn take_back(ctx: &Ctx, by: AccountNumber, edit: u64) -> Result<Drawn, Error> {
    let canvas = kept(ctx, edit)?.edit.canvas;
    let message = format!("edit {edit} taken back (account {by})");
    let asked = Asked::TakeBack { edit };
    let Landed { canvas, work, .. } =
        lands(ctx, by, &canvas, asked, message, numbered(ctx)?).await?;
    taken_back(ctx, kept(ctx, edit)?, by);
    Ok(Drawn {
        edit: None,
        link: link(ctx, &canvas, work.frame.as_deref()),
        stands: work.stands,
        faults: work.faults,
    })
}

/// A new file that files keeps.
struct Landed {
    /// Where it is kept, past any link its path went through.
    canvas: String,
    work: Work,
    is_another: bool,
}

/// Has a new file worked out and kept. Where somebody else's landed first it is worked out once more, on
/// theirs: each time around is one that they made.
async fn lands(
    ctx: &Ctx,
    by: AccountNumber,
    path: &str,
    asked: Asked,
    message: String,
    number: u64,
) -> Result<Landed, Error> {
    let undo = match &asked {
        Asked::TakeBack { edit } => Some(*edit),
        _ => None,
    };
    let asked = Query::Work { asked };
    let line = line(DRAWN, number);
    let program = ctx.env().program.clone();
    loop {
        let answered = ctx.query_outside(program.clone(), &asked).await;
        let answered = answered.map_err(|error| too_much(path, error))?;
        let Reply::Work(mut work) = answered else {
            return Err(unexpected_reply(&program, "Work", &answered));
        };
        if let Some(edit) = undo {
            kept(ctx, edit)?;
        }
        let Stood { snapshot, entry } = stood(ctx, path, None)?;
        if file_id(entry.as_ref())? != work.on {
            continue;
        }
        let canvas = entry
            .as_ref()
            .map_or_else(|| path.to_owned(), |e| e.path.clone());
        names_a_canvas(&canvas)?;
        may_write(ctx, by, &canvas)?;
        let Some(file) = work.file.take() else {
            return Ok(Landed {
                canvas,
                work,
                is_another: false,
            });
        };
        let exec = matches!(
            entry,
            Some(EntryInfo {
                node: Node::File { exec: true, .. },
                ..
            })
        );
        let put = Change::Put {
            path: canvas.clone(),
            exec,
            meta: entry.map(|entry| entry.meta).unwrap_or_default(),
            size: file.len() as u64,
            blobs: put_blobs(ctx, &line, &file)?,
        };
        let commit = Commit {
            base: snapshot,
            message: message.clone(),
            changes: vec![put],
        };
        let landed = files_trait::commit(ctx, commit).await;
        ctx.blob_release_lines(line.clone());
        match landed {
            Ok(_) => {
                return Ok(Landed {
                    canvas,
                    work,
                    is_another: true,
                });
            }
            Err(refused) if refused.code == code::STALE => {}
            Err(refused) => return Err(refused),
        }
    }
}

/// What is said of a draw that costs more than the network gives one read: whoever drew can't tell from
/// a run that was stopped that it is the canvas that is too large, nor what to do then.
fn too_much(canvas: &str, error: Error) -> Error {
    if error.code != code::TRAP {
        return error;
    }
    invalid(format!(
        "{canvas} stays as it is: the run that works a draw out was stopped ({}). One that spent its fuel met more than the network lets it read and write at once, on this canvas or on one it copies from: ask for fewer steps, or begin a canvas for the screen alone and draw on that. A file that Canvas has not saved since it keeps each screen in a part of its own costs several times as much: have somebody make one change to it in Canvas, and draw again",
        error.message
    ))
}

/// Files lets this program write what its own account may. Whoever asks for a draw has to be let too:
/// by the nearest path on the way up that is kept to somebody, and where none is, anyone is. Where a
/// program fills the access role, a list of its own can keep the path as well, and both have to let them.
fn may_write(ctx: &QueryCtx, by: AccountNumber, path: &str) -> Result<(), Error> {
    let program = files_trait::seated(ctx).unwrap_or_default();
    let access_is_filled = ::program::access_checker(&ctx.env().roles).is_some();
    let listed = match access_is_filled {
        true => ctx.ask_role(access_role::ask::Writers {
            program: program.clone(),
            key: path.to_owned(),
        })?,
        false => access_role::Writers::Anyone,
    };
    if let access_role::Writers::Listed { at, owner, list } = listed
        && !list.allows(owner.as_ref(), &[access_role::Party::Account(by)])
    {
        let owner = owner.map(|owner| match owner {
            access_role::Party::Account(number) => Party::Account(number),
            access_role::Party::Program(program) => Party::Program(program),
        });
        return Err(kept_from(ctx, by, &at, owner.as_ref())?);
    }
    for path in way_up(path) {
        let of = Of::Item {
            program: program.clone(),
            key: item(path),
        };
        let Some(owned) = ownership_role::rule(ctx, of.clone())? else {
            continue;
        };
        if ownership_role::lets(ctx, of, by)? {
            return Ok(());
        }
        return Err(kept_from(ctx, by, path, Some(&owned.owner))?);
    }
    Ok(())
}

fn kept_from(
    ctx: &QueryCtx,
    by: AccountNumber,
    path: &str,
    owner: Option<&Party>,
) -> Result<Error, Error> {
    let what = format!("files set_list for {path}, which adds account {by} to who writes there");
    let ask = match owner {
        Some(owner) => ownership_role::asked_to_sign(ctx, owner, &what)?,
        None => format!("Nobody owns {path}, so nobody can add you there: draw elsewhere"),
    };
    Ok(unauthorized(format!(
        "account {by} may not write in {path}, so nothing was drawn. {ask}"
    )))
}

/// The canvas as a link opens it, at one of its frames where that is known.
fn link(ctx: &QueryCtx, canvas: &str, frame: Option<&str>) -> String {
    screen_address(&ctx.env().program, canvas, frame)
}

pub(crate) fn screen_address(program: &str, canvas: &str, frame: Option<&str>) -> String {
    let way = canvas.split('/').filter(|name| !name.is_empty());
    let parts = frame.into_iter().flat_map(|id| id.split('/'));
    let way: Vec<&str> = way.chain(parts).collect();
    ducklink::path(program, &way).unwrap_or_default()
}
