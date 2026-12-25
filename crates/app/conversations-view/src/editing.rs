//! An edit of a posted message on its way: once, over the message as its box opened. What someone
//! else changed in it since is conversations' to put beside it.
use conversations_contract::message::Attachment;
use view::host::did_not_go;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::Conversation;
use crate::composer::{Draft, Send, Target};
use crate::seals::Seal;

enum Edited {
    Landed,
    Refused { said: String, did_not_go: bool },
}

impl Edited {
    fn of(answer: &Result<Submitted, Error>) -> Self {
        match design::failure(answer) {
            None => Self::Landed,
            Some(said) => Self::Refused {
                said,
                did_not_go: Submitted::refused(answer).is_some_and(did_not_go),
            },
        }
    }
}

struct Edit {
    target: Target,
    send: Send,
    files: Vec<Attachment>,
}

impl Conversation {
    pub(crate) fn as_opened(&self, body: &str) -> String {
        let mut opened = Draft::default();
        opened.seed(body, &self.mention_choices(body));
        opened.body().trim().to_owned()
    }

    pub(crate) fn is_editing(&self, key: &str) -> bool {
        self.editing().is_some_and(|open| open.key() == key)
    }

    pub(crate) fn save_edit(&mut self, target: Target, send: Send, cx: &mut Context<Self>) {
        let unwritten = match self.seal_wanted(target.channel(), cx) {
            Seal::Open => None,
            Seal::Sealed => Some(crate::words::SEALED_NO_EDIT),
            Seal::Unknown => Some(crate::words::SEAL_UNREAD),
        };
        let Some(mut draft) = self.drafts.get_mut(&target.key()) else {
            return;
        };
        let over = Some(draft.over.clone());
        let send = Send { over, ..send };
        let (files, _) = draft.take_files(&target);
        draft.in_flight.push(send.clone());
        let op = match unwritten {
            Some(why) => Err(why.to_owned()),
            None => crate::composer::op(String::new(), &send, &files, &target)
                .map_err(|refusal| design::sentence(&refusal)),
        };
        if let Some(call) = op.as_ref().ok().and_then(crate::compose::handed) {
            draft.sent_call(call, &send);
        }
        let edit = Edit {
            target,
            send,
            files,
        };
        let host = cx.host().unfelt();
        cx.spawn(async move |this, cx| {
            let edited = match op {
                Ok(op) => {
                    let answer = host.ask::<Submit<conversations_contract::Contract>>(op);
                    Edited::of(&answer.await)
                }
                Err(said) => Edited::Refused {
                    said,
                    did_not_go: true,
                },
            };
            let _ = this.update(cx, |chat, cx| chat.edited(edit, edited, cx));
        })
        .detach();
    }

    fn edited(&mut self, edit: Edit, edited: Edited, cx: &mut Context<Self>) {
        cx.notify();
        let key = edit.target.key();
        let is_open = self.is_editing(&key);
        let mut draft = self.drafts.entry(&key, cx);
        draft.complete_send(&edit.send);
        match edited {
            Edited::Landed => {
                let message = draft.edited.clone();
                draft.sent_files(&edit.files);
                draft.hush();
                drop(draft);
                if is_open {
                    self.menu = None;
                }
                self.read_refused(message, cx);
            }
            Edited::Refused { said, did_not_go } => {
                draft.note = said;
                draft.failed(edit.send);
                drop(draft);
                if did_not_go {
                    cx.haptic(Haptic::Failed);
                }
            }
        }
    }
}
