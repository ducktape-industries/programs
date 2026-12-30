//! The slots open to everyone: each program's whose terms take a call from anyone that names no
//! label, noted as the terms are written, so the newest of them is one read. The slots an earlier
//! build kept are noted by an upgrade, a page a run, and until its last page no answer is given.
use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use halo_contract::tables::OPEN_SLOTS;
use store::Item;

use crate::place::answers;
use crate::placements::{FOLLOWING, NODE_OF, seated, stands};
use crate::{PlacementId, Slot};

pub(crate) const ALL_NOTED: Item<bool> = Item::new("open-slots-noted");

pub(crate) fn note(ctx: &ExecCtx, program: &str, id: PlacementId) -> Result<(), Error> {
    let naming_no_label = &[];
    let from_whoever_it_is = None;
    let open = answers(ctx, id)?.takes(naming_no_label, from_whoever_it_is);
    let slot = (program.to_owned(), id);
    match open {
        true => OPEN_SLOTS.insert(ctx, &slot),
        false => OPEN_SLOTS.remove(ctx, &slot),
    }
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, program: &str, id: PlacementId) {
    OPEN_SLOTS.remove(ctx, &(program.to_owned(), id));
}

pub(crate) fn all_noted(ctx: &ExecCtx) {
    ALL_NOTED.put(ctx, &true);
}

pub(crate) fn note_a_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    size: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = NODE_OF.batch(ctx, after.as_deref(), size)?;
    for (id, _) in page.rows {
        if let Some((_, program)) = seated(ctx, id)? {
            note(ctx, &program, id)?;
        }
    }
    if page.next.is_none() {
        all_noted(ctx);
    }
    Ok(page.next)
}

pub(crate) fn newest(ctx: &QueryCtx, program: String) -> Result<Option<Slot>, Error> {
    if ALL_NOTED.get(ctx)?.is_none() {
        return Err(wrong_state(
            "halo is still noting which slots are open to everyone, a page at a time since its upgrade: ask again in a later block",
        ));
    }
    let not_yet_moved = FOLLOWING.get(ctx, &program)?;
    let mut newest = None;
    for program in std::iter::once(program).chain(not_yet_moved) {
        let last = OPEN_SLOTS.prefix_of(&program).reverse().limit(1);
        let noted = OPEN_SLOTS.scan(ctx, last)?.pop();
        newest = newest.max(noted.map(|(_, id)| id));
    }
    match newest {
        Some(id) => stands(ctx, id),
        None => Ok(None),
    }
}
