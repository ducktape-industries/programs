//! `Capability::Counts` came after programs that read the counts: until it did, a computer told each program
//! placed there what every other one did. So whoever placed one until then placed it with that, and it keeps
//! it by name where its code says it reads them. From then on a computer tells it to no other.
use ::program::requires::{self, SECTION};
use ::program::{Error, ExecCtx, QueryCtx, section};

use crate::placements::{OPTIONAL, optional, rostered, slots_for};
use crate::tables::{COUNTS_BY_NAME, GRANTS};
use crate::{Capability, may};

pub(crate) fn are_by_name(ctx: &ExecCtx) {
    COUNTS_BY_NAME.put(ctx, &true);
}

pub(crate) fn named_where_read(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    if COUNTS_BY_NAME.get(ctx)?.is_some() {
        return Ok(None);
    }
    let page = GRANTS.batch(ctx, after.as_deref(), size)?;
    for (program, _) in page.rows {
        if its_code_names_them(ctx, &program)? {
            stands_with_them(ctx, &program)?;
        }
    }
    if page.next.is_none() {
        are_by_name(ctx);
    }
    Ok(page.next)
}

fn stands_with_them(ctx: &ExecCtx, program: &String) -> Result<(), Error> {
    let mut beside = optional(ctx, program)?;
    if !beside.contains(&Capability::Counts) {
        beside.push(Capability::Counts);
        beside.sort();
        OPTIONAL.put(ctx, program, &beside);
    }
    for (node, _) in slots_for(ctx, program)? {
        may::adds(ctx, &node, program, &[Capability::Counts])?;
    }
    Ok(())
}

fn its_code_names_them(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let Some(code) = rostered(ctx, program)? else {
        return Ok(false);
    };
    let states = section::read(ctx, code, SECTION).ok().flatten();
    let states = states.and_then(|states| requires::read(&states).ok());
    let halo = states.and_then(|states| states.halo);
    Ok(halo.is_some_and(|halo| halo.optional.contains(&Capability::Counts)))
}
