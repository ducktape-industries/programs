//! The activity notice a new message at a part of a resource leaves in the conversation one part
//! above it, as the message's author, when the resource's program turned `NotifyParent` on: no
//! subject, so it reads as its link, the message's path on the reader's own chain.
use ::program::{Error, ExecCtx};

use crate::message::Status;
use crate::{Address, Block, MsgRow, Notice, Switch};

const ACTIVITY: &str = "activity";

pub(crate) fn tell(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let Some(child) = Address::of_root_key(&row.root_key) else {
        return Ok(());
    };
    let Some((_, above)) = child.anchor.split_last() else {
        return Ok(());
    };
    if !crate::opened::is_on(ctx, &child.resource.program, Switch::NotifyParent)? {
        return Ok(());
    }
    let program = ctx.env().program.to_string();
    let mut linked = child.clone();
    crate::names::Names::current(ctx).address(&mut linked)?;
    let path = crate::link::path(&linked, Some(row.seq));
    let segments: Vec<&str> = path.iter().map(String::as_str).collect();
    let notice = Notice {
        kind: ACTIVITY.to_owned(),
        group: row.message_id.clone(),
        subject: String::new(),
        link: ducklink::path(&program, &segments),
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let parent = Address::at(child.resource.clone(), above.to_vec());
    let message_id = crate::namespace::id(&program, &format!("parent.{}", row.message_id));
    crate::ops::placed(
        ctx,
        &row.author,
        parent.root_key(),
        message_id,
        vec![Block::Notice(notice)],
        None,
        false,
    )?;
    Ok(())
}
