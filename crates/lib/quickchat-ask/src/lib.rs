//! A composer's question to an agent: sent as quickchat's Ask under one message id, and held whole
//! with that id until it is known whether it was posted, so no other words ever go under it.
//! `runs_as` is the id quickchat runs under on this network, which its conversations are named by.
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::design::sentence;
use view::methods::{HostRandom, Submitted};
use view::prelude::*;
use view::{AsyncApp, Standing, WeakEntity};

/// A question and the message id it goes out with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, BorshSerialize, BorshDeserialize)]
pub struct Question {
    pub message_id: String,
    pub agent: u64,
    pub text: String,
}

/// Where a composer's question stands. Kept across a view's instances, a question on its way or
/// in doubt comes back in doubt.
#[derive(Default)]
pub enum Asking {
    #[default]
    Idle,
    /// On its way: a question still without its message id was not sent yet.
    Sending {
        question: Option<Question>,
        _landing: Task<()>,
    },
    InDoubt {
        question: Question,
        looking: Option<Standing>,
    },
    Refused(String),
}

impl Asking {
    pub fn sending(&self) -> bool {
        matches!(self, Self::Sending { .. })
    }

    pub fn question(&self) -> Option<&Question> {
        match self {
            Self::Sending { question, .. } => question.as_ref(),
            Self::InDoubt { question, .. } => Some(question),
            Self::Idle | Self::Refused(_) => None,
        }
    }

    fn in_doubt(&self) -> Option<&Question> {
        self.question().filter(|_| !self.sending())
    }

    fn unlooked(asking: &mut Self) -> Option<Question> {
        match asking {
            Self::InDoubt {
                question,
                looking: None,
            } => Some(question.clone()),
            _ => None,
        }
    }
}

impl From<Option<Question>> for Asking {
    fn from(question: Option<Question>) -> Self {
        question.map_or(Self::Idle, |question| Self::InDoubt {
            question,
            looking: None,
        })
    }
}

impl Serialize for Asking {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        Serialize::serialize(&self.question(), s)
    }
}

impl<'de> Deserialize<'de> for Asking {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        <Option<Question> as Deserialize>::deserialize(d).map(Self::from)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Opened(u64),
    Refused(String),
    InDoubt,
}

/// Sends `text` to `agent` under a message id of its own. `at` finds the asking it stands in;
/// `landed` hears the text and how it went.
pub fn ask<V: 'static>(
    view: &mut V,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    runs_as: String,
    agent: u64,
    text: String,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let Some(asking) = at(view) else { return };
    cx.haptic(Haptic::Tap);
    let host = cx.host();
    let _landing = cx.spawn(async move |this, cx| {
        let bytes = match host.ask::<HostRandom>(16).await {
            Ok(bytes) => bytes,
            Err(refused) => {
                let refused = Asked::Refused(sentence(&refused));
                let _ = this.update(cx, |view, cx| {
                    end(at(view), None, &refused);
                    landed(view, &text, refused, cx);
                    cx.notify();
                });
                return;
            }
        };
        let question = Question {
            message_id: message_id(&bytes),
            agent,
            text,
        };
        let held = question.clone();
        let named = this.update(cx, |view, cx| {
            if let Some(Asking::Sending { question, .. }) = at(view) {
                *question = Some(held);
            }
            cx.notify();
        });
        if named.is_ok() {
            land(question, at, runs_as, landed, this, cx).await;
        }
    });
    *asking = Asking::Sending {
        question: None,
        _landing,
    };
    cx.notify();
}

/// Sends the question in doubt again, as it was and under its own message id.
pub fn again<V: 'static>(
    view: &mut V,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    runs_as: String,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let Some(asking) = at(view) else { return };
    let Some(question) = asking.in_doubt().cloned() else {
        return;
    };
    let sent = question.clone();
    let _landing = cx.spawn(async move |this, cx| land(sent, at, runs_as, landed, this, cx).await);
    *asking = Asking::Sending {
        question: Some(question),
        _landing,
    };
    cx.notify();
}

pub fn look<V: 'static>(
    view: &mut V,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    runs_as: String,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let at = Rc::new(at);
    let Some(question) = at(view).and_then(Asking::unlooked) else {
        return;
    };
    let (asked, message_id) = (question.clone(), question.message_id.clone());
    let (held, mut landed) = (at.clone(), Some(landed));
    let standing = cx.watch(
        conversations_contract::ask::MessageById { message_id },
        move |view, row, cx| {
            let Some(quickchat) = row.ok().and_then(|row| posted_in(&runs_as, row)) else {
                return;
            };
            let still = held(view).filter(|asking| asking.in_doubt() == Some(&question));
            let (Some(asking), Some(landed)) = (still, landed.take()) else {
                return;
            };
            *asking = Asking::Idle;
            landed(view, &question.text, Asked::Opened(quickchat), cx);
            cx.notify();
        },
    );
    if let Some(asking) = at(view) {
        *asking = Asking::InDoubt {
            question: asked,
            looking: Some(standing),
        };
    }
}

async fn land<V: 'static>(
    question: Question,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    runs_as: String,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    this: WeakEntity<V>,
    cx: &mut AsyncApp,
) {
    let asked = send(cx.host(), &runs_as, &question).await;
    let _ = this.update(cx, |view, cx| {
        end(at(view), Some(&question), &asked);
        landed(view, &question.text, asked, cx);
        cx.notify();
    });
}

fn end(asking: Option<&mut Asking>, question: Option<&Question>, asked: &Asked) {
    let Some(asking) = asking else { return };
    *asking = match asked {
        Asked::Opened(_) => Asking::Idle,
        Asked::Refused(why) => Asking::Refused(why.clone()),
        Asked::InDoubt => question.cloned().into(),
    };
}

/// Sends `question` once and says how it went.
pub async fn send(host: Host, runs_as: &str, question: &Question) -> Asked {
    sent(host, runs_as, question, op(question)).await
}

/// Sends `question` once as one the asker's list leaves out, for a screen that reads the answer
/// itself, and says how it went.
pub async fn send_aside(host: Host, runs_as: &str, question: &Question) -> Asked {
    let aside = quickchat_contract::Op::AskAside {
        agent: question.agent,
        message_id: question.message_id.clone(),
        blocks: conversations_contract::parse_message(&question.text),
    };
    sent(host, runs_as, question, aside).await
}

async fn sent(host: Host, runs_as: &str, question: &Question, op: quickchat_contract::Op) -> Asked {
    let sent = host.ask::<Submit<quickchat_contract::Contract>>(op).await;
    settled(host, runs_as, question, sent).await
}

pub fn op(question: &Question) -> quickchat_contract::Op {
    quickchat_contract::Op::Ask {
        agent: question.agent,
        message_id: question.message_id.clone(),
        blocks: conversations_contract::parse_message(&question.text),
    }
}

/// How `question` went by the answer to its [`op`], looking for its message where that does not say.
pub async fn settled(
    host: Host,
    runs_as: &str,
    question: &Question,
    sent: Result<Submitted, Error>,
) -> Asked {
    let taken = match sent {
        Ok(Submitted::Applied { output, .. }) => match quickchat_contract::view::opened(&output) {
            Some(quickchat) => return Asked::Opened(quickchat),
            None => None,
        },
        Ok(Submitted::InDoubt { .. }) => None,
        Ok(Submitted::Refused { refusal, .. }) if refusal.code == "already_exists" => {
            Some(sentence(&refusal))
        }
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
            return Asked::Refused(sentence(&refusal));
        }
    };
    let posted = posted(&host, runs_as, question.message_id.clone()).await;
    match (posted, taken) {
        (Ok(Some(quickchat)), _) => Asked::Opened(quickchat),
        (Ok(None), Some(said)) => Asked::Refused(said),
        (Ok(None), None) | (Err(_), _) => Asked::InDoubt,
    }
}

/// The quickchat a message was posted in, once it is.
pub async fn posted(host: &Host, runs_as: &str, message_id: String) -> Result<Option<u64>, Error> {
    let row = host
        .query(conversations_contract::ask::MessageById { message_id })
        .await?;
    Ok(posted_in(runs_as, row))
}

fn posted_in(runs_as: &str, row: Option<conversations_contract::MsgRow>) -> Option<u64> {
    row.and_then(|row| quickchat_contract::view::of_conversation(runs_as, &row.root_key))
}

fn message_id(bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("ask-{hex}")
}
