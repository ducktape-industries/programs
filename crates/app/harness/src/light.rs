//! Light inputs are retired: RetireLight rewrites each stored frame that is one as the post it
//! reads as and lets each held one go undelivered, a page a block, continuing until none is left.
use ::program::{Ctx, Error, invalid};
use store::PageRequest;

use crate::Body;
use crate::state::{FRAMES, HELD, HELD_ACTIVITY, HELD_CONTINUATIONS};

const MOST: u64 = 64;

pub(crate) async fn retire(
    ctx: &Ctx,
    held: bool,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("retiring light inputs needs a nonzero page limit"));
    }
    let page = PageRequest::resume(after, limit).bounded(MOST);
    let next = match held {
        false => {
            let rows = FRAMES.range_of(ctx, &(), &page)?;
            for (at, mut frame) in rows.items {
                if let Body::Light { author, text } = frame.body {
                    frame.body = Body::Post { author, text };
                    FRAMES.put(ctx, &at, &frame)?;
                }
            }
            Some((rows.next.is_none(), rows.next))
        }
        true => {
            let rows = HELD.range_of(ctx, &(), &page)?;
            for (at, body) in rows.items {
                if matches!(body, Body::Light { .. }) {
                    HELD.remove(ctx, &at);
                    HELD_ACTIVITY.remove(ctx, &at);
                    HELD_CONTINUATIONS.remove(ctx, &at);
                }
            }
            rows.next.map(|next| (true, Some(next)))
        }
    };
    let Some((held, after)) = next else {
        return Ok(());
    };
    let env = ctx.env();
    let op = crate::Op::RetireLight { held, after, limit };
    ctx.schedule(env.height + 1, &env.program, &op).await?;
    Ok(())
}
