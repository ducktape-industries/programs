//! The lines of the pane that lists a reader's inboxes, in the order they stand, and the keys that go
//! through them: every inbox as one, those pinned, the others as their reader put them, and each ending
//! with the names that appeared under it.
use view::design;
use view::prelude::*;

use email_contract::{Mailbox, MailboxId};

use crate::Email;
use crate::inboxes::{At, OPENS, Of};
use crate::route::Listed;

/// A line the keys stop at and a press opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    All,
    /// One that stands where its reader put it.
    Inbox {
        mailbox: MailboxId,
        address: String,
    },
    Ending {
        mailbox: MailboxId,
        address: String,
    },
    Name {
        mailbox: MailboxId,
        address: String,
        ending: MailboxId,
        /// When its newest mail was kept.
        newest: u64,
    },
    /// Reads on after the names of an ending that are shown.
    More(MailboxId),
}

pub(crate) enum Line {
    /// Over the pinned ones, or over the others where some are pinned.
    Head(&'static str),
    Pick(Pick),
    Reading,
    /// An ending nobody wrote to yet.
    NoneYet(String),
    Refused(MailboxId, Error),
}

impl Pick {
    pub(crate) fn mailbox(&self) -> Option<MailboxId> {
        match self {
            Pick::All | Pick::More(_) => None,
            Pick::Inbox { mailbox, .. }
            | Pick::Ending { mailbox, .. }
            | Pick::Name { mailbox, .. } => Some(*mailbox),
        }
    }

    /// The address its reader may carry to another place.
    pub(crate) fn carried(&self) -> Option<&String> {
        match self {
            Pick::Inbox { address, .. } => Some(address),
            _ => None,
        }
    }

    pub(crate) fn menu(&self) -> Option<Of> {
        let (mailbox, address, ending) = match self {
            Pick::All | Pick::More(_) => return None,
            Pick::Inbox { mailbox, address } | Pick::Ending { mailbox, address } => {
                (*mailbox, address, None)
            }
            Pick::Name {
                mailbox,
                address,
                ending,
                ..
            } => (*mailbox, address, Some(*ending)),
        };
        Some(Of::Inbox {
            mailbox,
            address: address.clone(),
            ending,
        })
    }
}

impl Email {
    pub(crate) fn pane_lines(&self) -> Vec<Line> {
        let stand = self.stand();
        let inboxes = |addresses: &[String]| -> Vec<Line> {
            let found = addresses.iter().filter(|address| self.is_found(address));
            let read = found.filter_map(|address| self.inbox_at(address));
            let picks = read.map(|mailbox| Pick::Inbox {
                mailbox: mailbox.id,
                address: mailbox.address.clone(),
            });
            picks.map(Line::Pick).collect()
        };
        let (pinned, mut others) = (inboxes(&stand.pinned), inboxes(&stand.order));
        others.extend(self.endings().flat_map(|ending| self.ending_lines(ending)));
        let has_pinned = !pinned.is_empty();
        let all = (!self.is_finding_address()).then_some(Line::Pick(Pick::All));
        let over_pinned = has_pinned.then(|| Line::Head(say!(pinned)));
        let over_others = (has_pinned && !others.is_empty()).then(|| Line::Head(say!(others)));
        let mut lines: Vec<Line> = all.into_iter().chain(over_pinned).chain(pinned).collect();
        lines.extend(over_others.into_iter().chain(others));
        lines
    }

    fn ending_lines(&self, ending: &Mailbox) -> Vec<Line> {
        let under = match self.is_unfolded(ending.id) {
            true => self.name_lines(ending),
            false => Vec::new(),
        };
        if under.is_empty() && !self.is_found(&ending.address) {
            return Vec::new();
        }
        let itself = Line::Pick(Pick::Ending {
            mailbox: ending.id,
            address: ending.address.clone(),
        });
        std::iter::once(itself).chain(under).collect()
    }

    fn name_lines(&self, ending: &Mailbox) -> Vec<Line> {
        let Some(names) = self.pane.names.get(&ending.id) else {
            return Vec::new();
        };
        let names = &names.get().rows;
        if let Some(refusal) = names.failed() {
            return vec![Line::Refused(ending.id, refusal.clone())];
        }
        if names.is_loading() {
            return vec![Line::Reading];
        }
        let found = names
            .rows()
            .iter()
            .filter(|name| self.is_found(&name.address));
        let picks = found.map(|name| Pick::Name {
            mailbox: name.mailbox,
            address: name.address.clone(),
            ending: ending.id,
            newest: name.newest.time,
        });
        let further = match names.refused() {
            Some(refusal) => Some(Line::Refused(ending.id, refusal.clone())),
            None => (names.goes_on()).then_some(Line::Pick(Pick::More(ending.id))),
        };
        let lines: Vec<Line> = picks.map(Line::Pick).chain(further).collect();
        match lines.is_empty() && !self.is_finding_address() {
            true => vec![Line::NoneYet(ending.address.clone())],
            false => lines,
        }
    }

    pub(crate) fn pane_picks(&self) -> Vec<Pick> {
        let lines = self.pane_lines().into_iter();
        let picks = lines.filter_map(|line| match line {
            Line::Pick(pick) => Some(pick),
            _ => None,
        });
        picks.collect()
    }

    /// Whether a line leads to the list that is open.
    pub(crate) fn is_open_list(&self, pick: &Pick) -> bool {
        match pick {
            Pick::All => self.listed.of.is_none(),
            _ => pick.mailbox().is_some_and(|it| self.listed.of == Some(it)),
        }
    }

    /// The line the keys are on: the one being carried, the one they came to, else the open list's.
    pub(crate) fn pane_at(&self, picks: &[Pick]) -> usize {
        let onto = self.pane.carrying.carried_onto();
        let carried = picks
            .iter()
            .position(|pick| onto.is_some() && pick.carried() == onto);
        let picked = self.pane.picked.as_ref();
        let came_to = || picks.iter().position(|pick| Some(pick) == picked);
        let open = || picks.iter().position(|pick| self.is_open_list(pick));
        carried.or_else(came_to).or_else(open).unwrap_or(0)
    }

    pub(crate) fn pick_in_pane(&mut self, pick: Pick, cx: &mut Context<Self>) {
        self.pane.picked = Some(pick);
        cx.notify();
    }

    pub(crate) fn more_names(&mut self, ending: MailboxId, cx: &mut Context<Self>) {
        if let Some(names) = self.pane.names.get(&ending).cloned() {
            names.update(cx, |names, cx| names.more(cx));
        }
    }

    pub(crate) fn press_in_pane(
        &mut self,
        pick: Pick,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let of = pick.mailbox();
        match &pick {
            Pick::More(ending) => {
                self.more_names(*ending, cx);
                return self.pick_in_pane(pick, cx);
            }
            Pick::Name {
                mailbox,
                address,
                ending,
                ..
            } => self.names_it((*mailbox, address), *ending),
            Pick::All | Pick::Inbox { .. } | Pick::Ending { .. } => {}
        }
        self.open_list(Listed::inbox(of), cx);
        window.focus(OPENS);
    }

    pub(crate) fn pane_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let picks = self.pane_picks();
        let at = self.pane_at(&picks);
        let Some(pick) = picks.get(at) else {
            return false;
        };
        let rows: Vec<String> = picks.iter().filter_map(Pick::carried).cloned().collect();
        if design::carried_by_keys(self, &rows, pick.carried(), event, window, cx) {
            return true;
        }
        let menu = pick
            .menu()
            .filter(|_| design::asks_for_menu(&event.keystroke));
        if let Some(of) = menu {
            self.pane.picked = Some(pick.clone());
            self.opens_menu(of, At::Row, window, cx);
            return true;
        }
        self.steps_in_pane(pick, picks.get(at + 1), event, cx)
    }

    /// Left and right fold and unfold an ending, and go between it and its names.
    fn steps_in_pane(
        &mut self,
        pick: &Pick,
        next: Option<&Pick>,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let goes_in = match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => return false,
            "right" => true,
            "left" => false,
            _ => return false,
        };
        let folds = match pick {
            Pick::Ending { mailbox, .. } => Some(*mailbox),
            _ => None,
        };
        let is_unfolded = folds.is_some_and(|ending| self.is_unfolded(ending));
        let over = match pick {
            Pick::Name { ending, .. } | Pick::More(ending) => Some(*ending),
            _ => None,
        };
        match (goes_in, folds) {
            (true, Some(_)) if is_unfolded => {
                let inside = next.filter(|next| matches!(next, Pick::Name { .. }));
                self.pane.picked = inside.or(Some(pick)).cloned();
            }
            (goes_in, Some(ending)) if goes_in != is_unfolded => self.unfold(ending, cx),
            (false, None) => {
                let ending = over.and_then(|ending| self.mailbox(ending));
                let ending = ending.map(|ending| Pick::Ending {
                    mailbox: ending.id,
                    address: ending.address.clone(),
                });
                self.pane.picked = ending.or_else(|| Some(pick.clone()));
            }
            _ => {}
        }
        cx.notify();
        true
    }
}
