use crate::{Address, Block, MsgRow};

pub const ACTIVITY: &str = "activity";

pub fn activity_id(program: &str, message_id: &str) -> String {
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
