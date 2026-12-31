//! What the writers of the messages held, and of those being written here, say they are up to, as
//! identity keeps it, said beside each name over its posts. A line that changes while it is on screen
//! rolls up out of the way of the next.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use identity_role::{AccountNumber, Known, Reference};
use view::prelude::*;
use view::{Div, Standing, Stateful};

use crate::message::ChatMessage;
use crate::state::Pane;
use crate::{Conversation, Room};

#[derive(Default)]
pub(crate) struct Statuses {
    asked: BTreeMap<AccountNumber, Standing>,
    says: BTreeMap<AccountNumber, Option<String>>,
    moves: design::Moves<(Pane, String), Option<String>>,
}

/// One post's line, and its newest change on screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    now: Option<String>,
    moved: Option<design::Moved<Option<String>>>,
}

fn status_of(known: Vec<Option<Open<Known>>>) -> Option<String> {
    let known: Known = known.into_iter().flatten().next()?.read()?;
    Some(known.status?.text)
}

impl Statuses {
    pub(crate) fn ask_again(&mut self) {
        self.asked
            .retain(|writer, _| self.says.contains_key(writer));
    }
}

impl Conversation {
    pub(crate) fn follow_statuses(&mut self, cx: &mut Context<Self>) {
        let held = self.room.as_ref().map(|room| room.held());
        let being_written = self.room.iter().flat_map(Room::unlisted);
        let being_written = being_written.map(|one| &one.row);
        let writers: BTreeSet<AccountNumber> = (held.iter())
            .flat_map(|held| held.rows())
            .chain(being_written)
            .filter_map(|row| row.author.account())
            .collect();
        drop(held);
        let statuses = &mut self.statuses;
        statuses.asked.retain(|writer, _| writers.contains(writer));
        statuses.says.retain(|writer, _| writers.contains(writer));
        for account in writers {
            if self.statuses.asked.contains_key(&account) {
                continue;
            }
            let asked = identity_role::ask::Who {
                are: vec![Reference::Account(account)],
            };
            let standing = cx.watch(asked, move |chat, known, cx| {
                let says = match known {
                    Ok(known) => status_of(known),
                    Err(refusal) => return cx.log_refused("what an account is up to", &refusal),
                };
                let was = chat.statuses.says.insert(account, says.clone());
                if was != Some(says) {
                    cx.notify();
                }
            });
            self.statuses.asked.insert(account, standing);
        }
    }

    pub(crate) fn status(&self, pane: Pane, message: &ChatMessage, cx: &App) -> Status {
        let writer = (message.from.account()).filter(|_| message.show_author);
        let Some(now) = writer.and_then(|writer| self.statuses.says.get(&writer)) else {
            return Status::default();
        };
        let now = now.clone();
        let row = (pane, message.id.clone());
        let moved = self.statuses.moves.row(row, now.clone(), cx);
        Status { now, moved }
    }
}

pub(crate) fn draw(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &App,
    theme: &Theme,
    ladder: &design::Ladder,
) -> Option<Stateful<Div>> {
    let Status { now, moved } = chat.status(pane, message, cx);
    let now = now?;
    let height = design::rem(18.);
    let pill = |part: &str, said: &str| {
        div()
            .id(format!("chat-message-{}-status{part}", message.id))
            .h(height)
            .min_w(px(0.))
            .max_w_full()
            .px(design::space::SM)
            .rounded_full()
            .bg(theme.surface_raised)
            .text_type(ladder.secondary)
            .line_height(height)
            .text_color(theme.muted)
            .truncate()
            .child(said.to_owned())
    };
    let shown = pill("", &now);
    Some(match moved {
        None => shown,
        Some(design::Moved { from: None, .. }) => shown.motion(design::arrives()),
        Some(design::Moved {
            from: Some(was),
            times,
        }) => {
            let place = format!("chat-message-{}-status-{times}", message.id);
            design::rolls(place, design::rem(20.), pill("-was", &was), shown)
        }
    })
}
