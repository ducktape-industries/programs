//! A composer's question to an agent: asked by the trait `questions` under one message id, in a
//! conversation of its own or in the one going with that agent ([`Talk`]), and held whole
//! with that id until it is known whether it was posted, so no other words ever go under it.
use std::rc::Rc;

use borsh::{BorshDeserialize, BorshSerialize};
use questions_trait::act;
pub use questions_trait::{Opened, Talk};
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
    Opened(Opened),
    Refused(String),
    InDoubt,
}

/// Sends `text` to `agent` under a message id of its own. `at` finds the asking it stands in; `landed`
/// hears the text and how it went.
pub fn ask<V: 'static>(
    view: &mut V,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    (agent, talk): (u64, Talk),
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
            land(question, at, talk, landed, this, cx).await;
        }
    });
    *asking = Asking::Sending {
        question: None,
        _landing,
    };
    cx.notify();
}

/// Sends the question in doubt again, as it was asked and under its own message id.
pub fn again<V: 'static>(
    view: &mut V,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    talk: Talk,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let Some(asking) = at(view) else { return };
    let Some(question) = asking.in_doubt().cloned() else {
        return;
    };
    let sent = question.clone();
    let _landing = cx.spawn(async move |this, cx| land(sent, at, talk, landed, this, cx).await);
    *asking = Asking::Sending {
        question: Some(question),
        _landing,
    };
    cx.notify();
}

pub fn look<V: 'static>(
    view: &mut V,
    at: impl Fn(&mut V) -> Option<&mut Asking> + 'static,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let at = Rc::new(at);
    let Some(question) = at(view).and_then(Asking::unlooked) else {
        return;
    };
    let (asked, message_id) = (question.clone(), question.message_id.clone());
    let (held, mut landed) = (at.clone(), Some(landed));
    let standing = cx.watch(asked_under(message_id), move |view, said, cx| {
        let Some(opened) = said.ok().and_then(stands_in) else {
            return;
        };
        let still = held(view).filter(|asking| asking.in_doubt() == Some(&question));
        let (Some(asking), Some(landed)) = (still, landed.take()) else {
            return;
        };
        *asking = Asking::Idle;
        landed(view, &question.text, Asked::Opened(opened), cx);
        cx.notify();
    });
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
    talk: Talk,
    landed: impl FnOnce(&mut V, &str, Asked, &mut Context<V>) + 'static,
    this: WeakEntity<V>,
    cx: &mut AsyncApp,
) {
    let asked = send(cx.host(), &question, talk).await;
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

fn asked_under(message_id: String) -> messaging_trait::ask::Message {
    messaging_trait::ask::Message {
        message_id,
        reader: None,
    }
}

fn stands_in(question: Option<messaging_trait::Message>) -> Option<Opened> {
    let at = question?.at.resource;
    Some(Opened { at })
}

/// Sends `question` once and says how it went.
pub async fn send(host: Host, question: &Question, talk: Talk) -> Asked {
    let sent = host.send(act_of(question, talk)).await;
    settled(host, question, sent).await
}

/// A question with no words opens the conversation alone.
pub fn act_of(question: &Question, talk: Talk) -> act::Ask {
    let blocks = match question.text.is_empty() {
        true => Vec::new(),
        false => messaging_trait::parse_message(&question.text),
    };
    act::Ask {
        agent: question.agent,
        message_id: question.message_id.clone(),
        blocks,
        talk,
    }
}

/// How `question` went by the answer to its op, looking whether it was put where that does not say.
pub async fn settled(host: Host, question: &Question, sent: Result<Submitted, Error>) -> Asked {
    let taken = match sent {
        Ok(Submitted::Applied { output, .. }) => match questions_trait::opened(&output) {
            Some(opened) => return Asked::Opened(opened),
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
    match (put(&host, question.message_id.clone()).await, taken) {
        (Ok(Some(opened)), _) => Asked::Opened(opened),
        (Ok(None), Some(said)) => Asked::Refused(said),
        (Ok(None), None) | (Err(_), _) => Asked::InDoubt,
    }
}

/// The conversation a question opened, once it did.
pub async fn put(host: &Host, message_id: String) -> Result<Option<Opened>, Error> {
    host.query(asked_under(message_id)).await.map(stands_in)
}

fn message_id(bytes: &[u8]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("ask-{hex}")
}
