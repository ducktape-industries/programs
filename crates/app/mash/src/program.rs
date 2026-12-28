//! The program: Sheet draws, and Print asks Sheet outside the block and keeps its answer in files.
use ::program::requires::Requires;
use ::program::schema::{Calls, Table};
use ::program::tools::Tools;
use ::program::{Awaiting, BlobId, Ctx, Error, ExecCtx, HashKind, Program, QueryCtx};
use files_contract::client::{read_here, resolved};
use files_contract::{CHUNK, CHUNK_SIZE, Change, Content};

use crate::{EXPOSURE_AS_IT_IS, Op, PROGRAM, Printed, Printing, Query, Reply, Sheet};
use crate::{kinds, picture, print};

const KEPT_BENEATH: &str = "/shared/mash";
const DRAWN: &[u8] = b"drawn/";
const PNG: &str = "image/png";
const JPEG: &str = "image/jpeg";

pub struct Mash;

impl Program for Mash {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const TABLES: &'static [Table] = &[];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const REQUIRES: Requires = Requires {
        programs: &[files_contract::PROGRAM],
        roles: &[],
        halo: None,
    };

    fn calls() -> Option<Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Sheet(printing) => sheet(ctx, printing).map(Reply::Sheet),
        }
    }
}

impl Awaiting for Mash {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Print(printing) => keep(&ctx, printing).await,
        }
    }
}

fn sheet(ctx: &QueryCtx, printing: Printing) -> Result<Sheet, Error> {
    let Printing {
        picture,
        words,
        exposure,
    } = printing;
    let exposure = f32::from(exposure.unwrap_or(EXPOSURE_AS_IT_IS)) / f32::from(EXPOSURE_AS_IT_IS);
    let text = print::text(&words)?;
    let (_, file) = read_here(ctx, &picture, None)?;
    let photograph = picture::opened(&picture, &file)?;
    let [width, height] = picture::even_sides_of_its_own_shape(&photograph);
    let (bytes, content_type) = if text.is_empty() {
        let light = picture::light(&photograph, [width, height]);
        (picture::jpeg(&light, exposure)?, JPEG)
    } else {
        let light = picture::light(&photograph, [width, height].map(|side| side / print::CELL));
        let kinds = kinds::kinds(&light, exposure);
        (
            picture::png(&print::printed(&kinds, &text)?, [width, height])?,
            PNG,
        )
    };
    Ok(Sheet {
        bytes,
        width,
        height,
        content_type: content_type.into(),
    })
}

fn kept_at(ctx: &ExecCtx, sheet: &Sheet) -> String {
    let named = &abi::hex(&ctx.sha256(sheet.bytes.clone()))[..16];
    let ending = sheet.content_type.trim_start_matches("image/");
    format!("{KEPT_BENEATH}/{named}.{ending}")
}

fn held_until_files_keeps_it(ctx: &ExecCtx, bytes: &[u8]) -> Result<Vec<BlobId>, Error> {
    ctx.blob_unread(CHUNK);
    let chunks = bytes.chunks(CHUNK_SIZE as usize).zip(0u64..);
    chunks
        .map(|(chunk, at)| {
            let line = [DRAWN, &at.to_be_bytes()].concat();
            ctx.blob_put_on(HashKind::Sha256, CHUNK, chunk, line)
        })
        .collect()
}

async fn keep(ctx: &Ctx, printing: Printing) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let message = format!("{} printed for account {account}", printing.picture);
    let asked = Query::Sheet(printing);
    let Reply::Sheet(sheet) = ctx.query_outside(ctx.env().program.clone(), &asked).await?;
    let path = kept_at(ctx, &sheet);
    let size = sheet.bytes.len() as u64;
    let put = Change::Put {
        path: path.clone(),
        exec: false,
        meta: Default::default(),
        content: Content::Chunks {
            size,
            chunks: held_until_files_keeps_it(ctx, &sheet.bytes)?,
        },
    };
    let commit = files_contract::Op::Commit {
        base: resolved(ctx, None)?,
        message,
        changes: vec![put],
    };
    let snapshot: BlobId = ctx.call(files_contract::PROGRAM, &commit).await?;
    ctx.blob_release_lines(DRAWN);
    ctx.set_return_data(abi::encode(&Printed {
        path,
        snapshot,
        size,
        width: sheet.width,
        height: sheet.height,
        content_type: sheet.content_type,
    }));
    Ok(())
}
