//! The messages that wait here to be sealed, kept in the device's store as well, each a record of its
//! own under its writer's account that lies sealed until its message goes or is stopped: one left as
//! the app closed is taken up once this device is in that account, and goes whichever room is open.
use conversation::frame::{self, PostAsk};
use view::prelude::*;
use view::store;

use crate::Chat;

fn records(account: u64) -> String {
    format!("waiting/{account}/")
}

fn record(account: u64, message_id: &str) -> String {
    format!("{}{message_id}", records(account))
}

async fn left(host: &Host, account: u64) -> Result<Vec<PostAsk>, Error> {
    let mut left = Vec::new();
    for label in store::list(host, &records(account)).await? {
        let words = files_sealed::kept_sealed(host, &label).await?;
        let Some(post) = words.and_then(|words| frame::decode::<PostAsk>(&words)) else {
            continue;
        };
        let message_id = post.message_id.clone();
        let asked = messaging_trait::ask::Message {
            message_id,
            reader: None,
        };
        match host.query(asked).await? {
            Some(_) => store::remove(host, &label),
            None => left.push(post),
        }
    }
    Ok(left)
}

impl Chat {
    pub(crate) fn keep_waiting(&mut self, post: PostAsk, cx: &mut Context<Self>) {
        let Some(account) = self.whose.account() else {
            return;
        };
        let (host, whose) = (cx.host(), self.whose.clone());
        let label = record(account, &post.message_id);
        let words = frame::encode(&post);
        let kept = async move { files_sealed::keep_sealed(&host, &label, &words).await };
        cx.land(kept, move |chat, kept, cx| {
            if let Err(refusal) = kept {
                cx.log_refused("keeping a message that waits", &refusal);
            }
            let has_gone = chat.frames.asks_for(&post).is_none();
            if has_gone & (chat.whose == whose) {
                chat.forget_waiting(&post.message_id, cx);
            }
        })
        .detach();
    }

    pub(crate) fn forget_waiting(&self, message_id: &str, cx: &mut Context<Self>) {
        if let Some(account) = self.whose.account() {
            store::remove(&cx.host(), &record(account, message_id));
        }
    }

    pub(crate) fn take_up_waiting(&mut self, cx: &mut Context<Self>) {
        let (host, whose) = (cx.host(), self.whose.clone());
        let Some(account) = whose.account() else {
            return;
        };
        let left = async move { left(&host, account).await };
        cx.land(left, move |chat, left, cx| {
            if chat.whose != whose {
                return;
            }
            let posts = match left {
                Ok(posts) => posts,
                Err(refusal) => return cx.log_refused("the messages left waiting", &refusal),
            };
            for post in posts {
                if chat.frames.asks_for(&post).is_none() {
                    chat.send_post(Vec::new(), post, false, cx);
                }
            }
        })
        .detach();
    }
}
