//! What a change's conversation was told, as the program in the messaging role took it.
use messaging_trait::{Address, Notice, Op, Resource, Said};
use other_messaging::Board;

use super::*;

pub const TALK: &str = "ducktape-industries/conversations";

pub fn seat(sandbox: &mut MemorySandbox) {
    sandbox.chain.seat::<Board>(TALK);
    sandbox.chain.register(TALK, 904);
}

pub fn heard(sandbox: &MemorySandbox) -> Vec<Op> {
    other_messaging::took(&sandbox.chain, TALK)
}

pub struct Told {
    pub at: Address,
    pub message_id: String,
    pub notice: Notice,
    pub by: Option<u64>,
    pub text: Option<String>,
}

pub fn told(ops: &[Op]) -> Vec<Told> {
    let notices = ops.iter().filter_map(|op| match op {
        Op::Post(post) => match &post.said {
            Said::Notice { notice, text, by } => Some(Told {
                at: post.at.clone(),
                message_id: post.message_id.clone(),
                notice: notice.clone(),
                by: *by,
                text: text.clone(),
            }),
            Said::Blocks(_) => None,
        },
        _ => None,
    });
    notices.collect()
}

pub fn change_one(repo: &str) -> Resource {
    forge::change_conversation(forge::PROGRAM, repo, 1)
}
