use crate::{Block, MsgRow};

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
