//! What the program in the messaging role took of forge-ci: each notice of a red check.
use messaging_trait::{Notice, Resource, Said};

pub const ROOMS: &str = "ducktape-industries/conversations";

/// One notice of a red check: where, what, and the line that tags someone.
pub struct Red {
    pub at: Resource,
    pub message_id: String,
    pub notice: Notice,
    pub text: Option<String>,
}

impl super::World {
    pub fn told(&self) -> Vec<Red> {
        let by_ci = messaging_trait::message_id(forge_ci::PROGRAM, "");
        let posts = other_messaging::posts(&self.chain, ROOMS);
        let notices = posts.into_iter().filter_map(|post| match post.said {
            Said::Notice { notice, text, .. } => Some(Red {
                at: post.at.resource,
                message_id: post.message_id,
                notice,
                text,
            }),
            Said::Blocks(_) => None,
        });
        notices
            .filter(|red| red.message_id.starts_with(&by_ci))
            .collect()
    }

    pub fn told_once(&self) -> Red {
        let mut told = self.told();
        assert_eq!(told.len(), 1, "one notice");
        told.remove(0)
    }
}
