//! What a computer's owner gives the program there before an op of the program's own that opens some of that
//! computer to somebody: halo keeps what the program may open, and the program opens no more than that.
use ::program::{Error, QueryCtx, wrong_state};
use abi::role::halo::Capability;
use halo_role::{Callers, Given, given, given_there, placing};

/// What the program lacks there of what an op of it opens, and halo's op that gives it.
pub struct First {
    lacks: Given,
    place: String,
}

/// None where the program on `node` was given all of `wants`, and where it stands on none there: whoever puts it
/// there then gives it what it opens.
pub fn given_first(ctx: &QueryCtx, node: &[u8], wants: &Given) -> Result<Option<First>, Error> {
    let program = &ctx.env().program;
    let Some(has) = given_there(ctx, node, program)? else {
        return Ok(None);
    };
    let mut lacks = given::beyond(&has, wants);
    let opens_every_folder = has.has(Capability::Shell);
    if opens_every_folder {
        lacks.folders.clear();
    }
    if given::is_nothing(&lacks) {
        return Ok(None);
    }
    let nobody_new = Callers::Named(Vec::new());
    let place = placing(ctx, node, program, &lacks, nobody_new)?.written();
    Ok(Some(First { lacks, place }))
}

/// What the owner is asked to sign by whoever may not send this op themselves.
pub fn this_op_after(first: Option<&First>) -> String {
    match first {
        Some(First { place, .. }) => {
            format!("halo's op {place} and then this op, both in one request")
        }
        None => "this op".to_owned(),
    }
}

impl First {
    /// To the owner, who sent the op without it.
    pub fn is_missing(&self, ctx: &QueryCtx, node: &[u8]) -> Error {
        wrong_state(format!(
            "node {} doesn't let {} {} yet, and this op opens only what it lets it: its owner lets it with halo's op {}, and sends this one after it",
            abi::hex(node),
            ctx.env().program,
            given::would(&self.lacks).join(" and "),
            self.place
        ))
    }
}
