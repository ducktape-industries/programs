//! Who had the open change's acts sent. An agent that a person entrusted with forge's ops opens,
//! reviews, merges or closes in that person's name, and identity keeps who it was (`HadSent`), by the
//! block the op ran in. The person is named with the agent wherever the change names them for an act.
use forge_contract::{ChangeState, Principal, Query, Reply};
use identity_contract::{DoneFor, SentAt, ask};
use messaging_trait::Message;
use view::prelude::*;

use crate::select::ChangeEvent;
use crate::state::Forge;

#[derive(Default)]
pub(crate) struct Via {
    /// The line of its conversation that says the change was closed, and the block that ran in.
    closing: Option<String>,
    closed_in: Reread<Option<u64>>,
    asked: Vec<SentAt>,
    sent: Reread<Vec<DoneFor>>,
}

/// An act the change names somebody for, with the block it was done in where the change itself does
/// not keep it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Opened,
    Reviewed(u64),
    /// Asked to merge: it lands in a later block where it waits in a line.
    Merged,
    Closed,
}

impl Act {
    fn ops(self) -> &'static [&'static str] {
        match self {
            Act::Opened => &["change_open", "tool"],
            Act::Reviewed(_) => &["review_submit", "tool"],
            Act::Merged => &["merge_ask", "squash_merge", "merge"],
            Act::Closed => &["change_close", "tool"],
        }
    }

    fn of(event: ChangeEvent<'_>) -> Option<Act> {
        match event {
            ChangeEvent::Opened => Some(Act::Opened),
            ChangeEvent::Review(review) => Some(Act::Reviewed(review.height)),
            ChangeEvent::Merged { .. } => Some(Act::Merged),
            ChangeEvent::Closed { .. } => Some(Act::Closed),
            ChangeEvent::Reply | ChangeEvent::Told => None,
        }
    }
}

impl Forge {
    pub(crate) fn merge_asked_query(&self) -> Option<Query> {
        let (change, ..) = self.change()?;
        let is_merged = change.state == ChangeState::Merged;
        is_merged.then(|| Query::MergeAskedAt {
            repo: self.repo_name(),
            n: change.n,
        })
    }

    fn height_of(&self, act: Act) -> Option<u64> {
        match act {
            Act::Opened => Some(self.change()?.0.created_height),
            Act::Reviewed(height) => Some(height),
            Act::Closed => *self.via.closed_in.ready()?,
            Act::Merged => match self.ready(&self.merge_asked_query()?)? {
                Reply::MergeAskedAt(height) => *height,
                _ => None,
            },
        }
    }

    fn closing(&self) -> Option<&Message> {
        let closes = |row: &&Message| {
            matches!(
                self.change_event(row),
                Some(ChangeEvent::Closed { by: Some(_) })
            )
        };
        self.conversation()?.find(closes)
    }

    fn acts(&self) -> Vec<(&Principal, Act)> {
        let Some((change, _, _, reviews)) = self.change() else {
            return Vec::new();
        };
        let reviews = reviews.items.iter();
        let reviews = reviews.map(|review| (&review.author, Act::Reviewed(review.height)));
        let merged = change.merged_by.as_ref().map(|by| (by, Act::Merged));
        let closed = change.closed_by.as_ref().map(|by| (by, Act::Closed));
        std::iter::once((&change.author, Act::Opened))
            .chain(reviews)
            .chain(merged)
            .chain(closed)
            .collect()
    }

    /// Asks who had them sent as the acts the change shows change.
    pub(crate) fn settle_via(&mut self, cx: &mut Context<Self>) {
        let closing = self.closing().map(|line| line.message_id.clone());
        if self.via.closing != closing {
            self.via.closing = closing;
            self.read_closed_in(cx);
        }
        let sent_at = |(by, act): (&Principal, Act)| {
            Some(SentAt {
                account: by.account()?,
                program: self.program().to_owned(),
                height: self.height_of(act)?,
            })
        };
        let asked: Vec<SentAt> = self.acts().into_iter().filter_map(sent_at).collect();
        if self.via.asked != asked {
            self.via.asked = asked;
            self.read_via(cx);
        }
    }

    fn read_closed_in(&mut self, cx: &mut Context<Self>) {
        let message_ids: Vec<String> = self.via.closing.clone().into_iter().collect();
        cx.reread_then(
            self,
            |forge| &mut forge.via.closed_in,
            move |_, reading| {
                let host = reading.host();
                async move {
                    let ran = match message_ids.is_empty() {
                        true => Vec::new(),
                        false => {
                            (host.query(messaging_trait::ask::PostedIn { message_ids })).await?
                        }
                    };
                    Ok(ran.into_iter().next().flatten())
                }
            },
            Self::read_closed_in,
            |forge, cx| {
                if let Loadable::Failed(refusal) = &*forge.via.closed_in {
                    cx.log_refused("the block a change was closed in", refusal);
                }
                forge.settle_via(cx);
            },
        );
    }

    fn read_via(&mut self, cx: &mut Context<Self>) {
        let ops = self.via.asked.clone();
        cx.reread_then(
            self,
            |forge| &mut forge.via.sent,
            move |_, reading| {
                let host = reading.host();
                async move {
                    let sent = match ops.is_empty() {
                        true => Vec::new(),
                        false => host.query(ask::HadSent { ops }).await?,
                    };
                    Ok(sent.iter().filter_map(|sent| sent.read()).collect())
                }
            },
            Self::read_via,
            |forge, cx| {
                if let Loadable::Failed(refusal) = &*forge.via.sent {
                    cx.log_refused("who had a change's acts sent", refusal);
                }
            },
        );
    }

    fn had_sent(&self, by: &Principal, act: Act) -> Option<Principal> {
        let (account, height) = (by.account()?, self.height_of(act)?);
        let mut sent = self.via.sent.ready()?.iter();
        let sent = sent.find(|sent| {
            let is_there = (sent.account, sent.height) == (account, height);
            is_there && act.ops().contains(&sent.op.op.as_str())
        })?;
        Some(Principal::Account(sent.by))
    }

    /// Whom the change names for an act: the person it counts as, with the agent that had it sent.
    pub(crate) fn who_did(&self, by: &Principal, act: Act) -> String {
        let name = self.principal_name(by);
        match self.had_sent(by, act) {
            Some(via) => say!(name_via_agent, name, agent = self.principal_name(&via)),
            None => name,
        }
    }

    pub(crate) fn who_did_event(&self, by: &Principal, event: ChangeEvent<'_>) -> String {
        match Act::of(event) {
            Some(act) => self.who_did(by, act),
            None => self.principal_name(by),
        }
    }
}
