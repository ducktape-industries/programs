//! The activity notice a new message at a part of a resource leaves in the conversation one part
//! above it, as the message's author, when the resource's program turned `NotifyParent` on: no
//! subject, so it reads as its link, the message's path on the reader's own chain.
use ::program::{Error, ExecCtx};

use crate::message::Status;
use crate::{Address, Block, MsgRow, Notice, Switch};

const ACTIVITY: &str = "activity";

fn activity_id(program: &str, message_id: &str) -> String {
    crate::namespace::id(program, &format!("parent.{message_id}"))
}

impl MsgRow {
    pub fn source_message_id(&self) -> &str {
        let [Block::Notice(note)] = self.blocks.as_slice() else {
            return &self.message_id;
        };
        let activity =
            note.kind == ACTIVITY && self.message_id == activity_id(crate::PROGRAM, &note.group);
        if activity {
            &note.group
        } else {
            &self.message_id
        }
    }
}

pub async fn parent_activity<E, F, G>(
    at: Address,
    seq: u64,
    around: impl FnOnce(crate::ask::MessagesAroundAt) -> F,
    by_id: impl FnOnce(crate::ask::MessageById) -> G,
) -> Result<Option<u64>, E>
where
    F: Future<Output = Result<Vec<MsgRow>, E>>,
    G: Future<Output = Result<Option<MsgRow>, E>>,
{
    let mut parent = at.clone();
    if parent.anchor.pop().is_none() {
        return Ok(None);
    }
    let rows = around(crate::ask::MessagesAroundAt {
        at,
        seq,
        viewer: Vec::new(),
        page: crate::PageRequest {
            after: None,
            limit: Some(1),
        },
    })
    .await?;
    let Some(source) = rows.iter().find(|row| row.seq == seq) else {
        return Ok(None);
    };
    let message_id = activity_id(crate::PROGRAM, &source.message_id);
    let activity = by_id(crate::ask::MessageById { message_id }).await?;
    Ok(activity
        .filter(|row| row.root_key == parent.root_key())
        .filter(|row| !row.deleted)
        .filter(|row| {
            row.notice()
                .is_some_and(|note| note.group == source.message_id)
        })
        .map(|row| row.seq))
}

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
    let message_id = activity_id(&program, &row.message_id);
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
