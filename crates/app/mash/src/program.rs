//! The program: Sheet draws, and Print asks Sheet outside the block and keeps its answer in files.
use ::program::requires::Requires;
use ::program::schema::{Calls, Table};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx};
use files_trait::{Change, Commit, put_blobs, read_here, resolved};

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
        programs: &[],
        roles: &[files_trait::NAME],
        halo: None,
    };

    const ASKS: ::program::implements::Traits = ::program::asks!();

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
        size,
        blobs: put_blobs(ctx, DRAWN, &sheet.bytes)?,
    };
    let commit = Commit {
        base: resolved(ctx, None)?,
        message,
        changes: vec![put],
    };
    let snapshot = files_trait::commit(ctx, commit).await?.id();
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
