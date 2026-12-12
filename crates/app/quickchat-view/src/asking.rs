//! The composer's ask: quickchat's Ask to the app's quickchat agent under one message id, kept
//! while the answer is in doubt, so sending again finds the quickchat the first send opened.
use view::methods::{HostRandom, Submitted};
use view::prelude::*;

/// Where the composer's ask stands.
#[derive(Default)]
pub(crate) enum Asking {
    #[default]
    Idle,
    Sending {
        _landing: Task<()>,
    },
    InDoubt(String),
    Refused(String),
}

impl Asking {
    pub(crate) fn sending(&self) -> bool {
        matches!(self, Self::Sending { .. })
    }

    pub(crate) fn kept_id(&self) -> Option<String> {
        match self {
            Self::InDoubt(message_id) => Some(message_id.clone()),
            Self::Idle | Self::Sending { .. } | Self::Refused(_) => None,
        }
    }
}

/// What one send came to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asked {
    Opened(u64),
    Refused(String),
    InDoubt(String),
}

pub(crate) async fn ask(host: Host, agent: u64, kept: Option<String>, text: String) -> Asked {
    let message_id = match kept {
        Some(message_id) => message_id,
        None => match host.ask::<HostRandom>(16).await {
            Ok(bytes) => message_id(&bytes),
            Err(refused) => return Asked::Refused(refused.message),
        },
    };
    let op = quickchat::Op::Ask {
        agent,
        message_id: message_id.clone(),
        blocks: conversations::parse_message(&text),
    };
    let sent = host.ask::<Submit<quickchat::Quickchat>>(op).await;
    match sent {
        Ok(Submitted::Applied { output, .. }) => match quickchat::view::opened(&output) {
            Some(quickchat) => Asked::Opened(quickchat),
            None => Asked::InDoubt(message_id),
        },
        Ok(Submitted::Refused { refusal, .. }) if refusal.code == "already_exists" => {
            posted(&host, message_id, refusal.message).await
        }
        Ok(Submitted::Refused { refusal, .. }) => Asked::Refused(refusal.message),
        Ok(Submitted::InDoubt { .. }) => Asked::InDoubt(message_id),
        Err(refused) => Asked::Refused(refused.message),
    }
}

async fn posted(host: &Host, message_id: String, said: String) -> Asked {
    let asked = conversations::ask::MessageById { message_id };
    let posted_in = match host.query(asked).await {
        Ok(Some(row)) => quickchat::view::of_conversation(&row.root_key),
        Ok(None) | Err(_) => None,
    };
    match posted_in {
        Some(quickchat) => Asked::Opened(quickchat),
        None => Asked::Refused(said),
    }
}

fn message_id(bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("ask-{hex}")
}
