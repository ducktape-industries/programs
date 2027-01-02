//! The lanes: each is listed for good at the next id.
use abi::role::halo::UNNUMBERED;
use halo_role::{Class, Lane, LaneId, MAX_NAME};
use program::{Error, ExecCtx, already_exists, invalid, unauthorized};

use crate::rows::LANES;

pub(crate) fn open(ctx: &ExecCtx, name: String, cap: Class) -> Result<(), Error> {
    may_open(ctx, &name)?;
    let is_sized = (1..=MAX_NAME).contains(&name.len());
    let reads = name.bytes().all(|byte| byte.is_ascii_graphic());
    if !(is_sized & reads) {
        return Err(invalid(format!(
            "a lane's name is 1 to {MAX_NAME} printable ASCII bytes, not {name:?}"
        )));
    }
    if LANES.has(ctx, &name) {
        return Err(already_exists(format!("the lane {name} is listed already")));
    }
    let before = LANES.all(ctx)?.len();
    let lane = Lane {
        name,
        id: LaneId::try_from(before).unwrap_or(UNNUMBERED),
        cap,
        enabled: true,
        pinned: false,
        since: ctx.env().height,
    };
    LANES.put(ctx, &lane.name, &lane);
    Ok(())
}

fn may_open(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    if ctx.env().authority().is_ok() {
        return Ok(());
    }
    let by = ctx.env().sending_program()?;
    match name.starts_with(&format!("{by}/")) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "{by} opens lanes named {by}/… alone, not {name}: any other is the validators' vote"
        ))),
    }
}
