//! The accounts listed, line by line under the head of their group. `Members::lay` lays them as what
//! is held, the chip or the filter moves, so a draw builds the lines on screen and no others.
use std::rc::Rc;

use identity_contract::UnusedInvite;
use identity_role::Known;
use view::prelude::*;

use crate::{Group, Members, Told, known, words};

/// One line of the list. A member's is its place among the accounts listed.
pub(crate) enum Line {
    Invitation(Invitation),
    AwaitingAccounts,
    Head { group: Group, count: String },
    Member(usize, Rc<Known>),
    More(Group),
    FoundMore,
    Foot,
}

pub(crate) enum Invitation {
    Heading(Option<u64>),
    Row(UnusedInvite),
    End,
}

/// Which line a line is, whatever it says and wherever it stands.
#[derive(PartialEq, Eq, Hash)]
enum Key<'a> {
    Invited,
    Invite(&'a [u8]),
    InvitesEnd,
    AwaitingAccounts,
    Head(Group),
    Member(u64),
    More(Group),
    FoundMore,
    Foot,
}

impl Line {
    fn key(&self) -> Key<'_> {
        match self {
            Line::Invitation(Invitation::Heading(_)) => Key::Invited,
            Line::Invitation(Invitation::Row(invite)) => Key::Invite(&invite.key),
            Line::Invitation(Invitation::End) => Key::InvitesEnd,
            Line::AwaitingAccounts => Key::AwaitingAccounts,
            Line::Head { group, .. } => Key::Head(*group),
            Line::Member(_, face) => Key::Member(face.number),
            Line::More(group) => Key::More(*group),
            Line::FoundMore => Key::FoundMore,
            Line::Foot => Key::Foot,
        }
    }
}

/// What the reader narrows the list by: the chip that is on and the filter's words.
#[derive(Default, PartialEq)]
struct Narrowed {
    only: Option<Group>,
    text: String,
}

pub(crate) struct Laid {
    narrowed: Narrowed,
    lines: Vec<Line>,
    pub(crate) drawn: ListState,
}

impl Default for Laid {
    fn default() -> Self {
        Self {
            narrowed: Narrowed::default(),
            lines: Vec::new(),
            drawn: ListState::new(0, ListAlignment::Top, px(0.)),
        }
    }
}

impl Laid {
    pub(crate) fn line(&self, at: usize) -> Option<&Line> {
        self.lines.get(at)
    }

    pub(crate) fn members(&self) -> impl Iterator<Item = &Known> {
        self.lines.iter().filter_map(|line| match line {
            Line::Member(_, face) => Some(face.as_ref()),
            _ => None,
        })
    }

    pub(crate) fn number(&self, place: usize) -> Option<u64> {
        self.members().nth(place).map(|face| face.number)
    }

    pub(crate) fn place_of(&self, number: u64) -> Option<usize> {
        self.members().position(|face| face.number == number)
    }

    pub(crate) fn goes_on(&self) -> bool {
        let more = |line: &Line| matches!(line, Line::More(_) | Line::FoundMore);
        self.lines.iter().any(more)
    }

    pub(crate) fn reveal(&self, place: usize) {
        let is_it = |line: &Line| matches!(line, Line::Member(at, _) if *at == place);
        let Some(line) = self.lines.iter().position(is_it) else {
            return;
        };
        let is_last = place + 1 == self.members().count();
        let jumps_to = match (place, is_last) {
            (0, _) => Some(line.saturating_sub(1)),
            (_, true) => Some(line),
            (_, false) => None,
        };
        match jumps_to {
            Some(item_ix) => self.drawn.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            }),
            None => self.drawn.scroll_to_reveal_item(line),
        }
    }

    fn lay(&mut self, narrowed: Narrowed, lines: Vec<Line>) {
        match self.narrowed == narrowed {
            true => self.follow(&lines),
            false => self.drawn.reset(lines.len()),
        }
        (self.narrowed, self.lines) = (narrowed, lines);
    }

    fn follow(&self, now: &[Line]) {
        fn keys(lines: &[Line]) -> Vec<Key<'_>> {
            lines.iter().map(Line::key).collect()
        }
        self.drawn.follow_from_top(&keys(&self.lines), &keys(now));
    }
}

/// What stands in the list's place while there is nobody to list.
pub(crate) enum Instead<'a> {
    /// the first read is on its way
    Reading,
    Refused(&'a Error),
    Nobody {
        /// the empty state's element id
        id: &'static str,
        /// what is missing
        title: &'static str,
        /// and why
        detail: String,
    },
}

fn waits_for(refused: Option<&Error>, is_loading: bool) -> Option<Instead<'_>> {
    match refused {
        Some(refusal) => Some(Instead::Refused(refusal)),
        None => is_loading.then_some(Instead::Reading),
    }
}

/// One group's accounts, as far as they are read.
struct Listed {
    group: Group,
    faces: Vec<Rc<Known>>,
    count: String,
    goes_on: bool,
}

impl Members {
    pub(crate) fn lay(&mut self) {
        let mut lines = Vec::new();
        if self.only.is_none() & !self.finds() {
            self.invites(&mut lines);
        }
        match self.waits() {
            Some(_) if !lines.is_empty() => lines.push(Line::AwaitingAccounts),
            Some(Instead::Reading) if !self.has_invitations() => return,
            Some(_) => {}
            None => self.accounts_in(&mut lines),
        }
        if !lines.is_empty() {
            lines.push(Line::Foot);
        }
        let narrowed = Narrowed {
            only: self.only,
            text: self.filter.text().trim().to_owned(),
        };
        self.laid.lay(narrowed, lines);
    }

    fn has_invitations(&self) -> bool {
        matches!(self.laid.line(0), Some(Line::Invitation(_)))
    }

    pub(crate) fn is_reading(&self) -> bool {
        !self.has_invitations() && matches!(self.waits(), Some(Instead::Reading))
    }

    pub(crate) fn lists_nobody(&self) -> bool {
        self.laid.lines.is_empty()
    }

    pub(crate) fn instead(&self) -> Option<Instead<'_>> {
        if self.has_invitations() {
            return None;
        }
        let nobody = || self.lists_nobody().then(|| self.nobody());
        self.waits().or_else(nobody)
    }

    pub(crate) fn filtered(&self) -> Option<design::Said> {
        if self.filter.is_blank() {
            return None;
        }
        let is_said_whole = !self.found.is_out(self.filter.text().trim());
        let words = match self.instead() {
            None if is_said_whole => {
                words::matching(self.laid.members().count(), self.laid.goes_on())
            }
            Some(Instead::Nobody { detail, .. }) => detail,
            None | Some(Instead::Reading | Instead::Refused(_)) => return None,
        };
        Some(design::Said::polite(words))
    }

    fn finds(&self) -> bool {
        !self.filter.text().trim().is_empty()
    }

    pub(crate) fn seeks(&self) -> bool {
        let is_out = self.found.is_out(self.filter.text().trim());
        let goes_on = is_out || self.found.reads_further();
        goes_on && self.finds() && self.matching().iter().all(|listed| listed.faces.is_empty())
    }

    pub(crate) fn waits(&self) -> Option<Instead<'_>> {
        if self.finds() {
            let is_loading = self.found.is_loading() || self.seeks();
            return waits_for(self.found.refused(), is_loading);
        }
        self.groups().find_map(|group| {
            let list = self.lists.get(group as usize);
            let refused = list.and_then(|list| list.failed());
            waits_for(refused, list.is_none_or(|list| list.is_loading()))
        })
    }

    fn nobody(&self) -> Instead<'_> {
        if self.count() == Some(0) {
            return Instead::Nobody {
                id: "members-empty",
                title: say!(no_accounts),
                detail: say!(people_and_agents_show_here).into(),
            };
        }
        let leaves_some_unread = self.finds() & self.found.goes_on();
        if leaves_some_unread {
            return Instead::Nobody {
                id: "members-no-match-yet",
                title: say!(nothing_matches_so_far),
                detail: say!(more_accounts_match_than_could).into(),
            };
        }
        let only = self.only.map(Group::label);
        let is_filtered = !self.filter.text().trim().is_empty();
        Instead::Nobody {
            id: "members-no-match",
            title: say!(nothing_matches),
            detail: words::no_match(is_filtered, only),
        }
    }

    fn groups(&self) -> impl Iterator<Item = Group> {
        let only = self.only;
        let shown = move |group: &Group| only.is_none_or(|only| only == *group);
        Group::ALL.into_iter().filter(shown)
    }

    fn invites(&self, lines: &mut Vec<Line>) {
        let Some(standing) = self.device.standing.as_ref() else {
            return;
        };
        let mut offered = standing
            .rows()
            .iter()
            .filter(|invite| self.device.lists(&invite.key))
            .peekable();
        let first = offered.peek().map(|invite| invite.until);
        let problem = self.device.refused(crate::invites::InvitePart::Unused);
        let end = standing.failed().is_some()
            || standing.stale().is_some()
            || standing.goes_on()
            || problem.is_some();
        if first.is_none() & !end {
            return;
        }
        lines.push(Line::Invitation(Invitation::Heading(
            first.filter(|_| !end),
        )));
        lines.extend(offered.cloned().map(Invitation::Row).map(Line::Invitation));
        lines.extend(end.then_some(Line::Invitation(Invitation::End)));
    }

    fn accounts_in(&self, lines: &mut Vec<Line>) {
        let listed = match self.finds() {
            true => self.matching(),
            false => self.listed(),
        };
        let mut places = 0..;
        for listed in listed.into_iter().filter(|listed| !listed.faces.is_empty()) {
            let (group, count) = (listed.group, listed.count);
            lines.push(Line::Head { group, count });
            let members = listed.faces.into_iter().zip(places.by_ref());
            lines.extend(members.map(|(face, place)| Line::Member(place, face)));
            lines.extend(listed.goes_on.then_some(Line::More(group)));
        }
        if !lines.is_empty() {
            let more = self.finds() & self.found.goes_on();
            lines.extend(more.then_some(Line::FoundMore));
        }
    }

    fn listed(&self) -> Vec<Listed> {
        let listed = |group: Group| {
            let list = self.lists.get(group as usize)?;
            let count = match (self.counts.of(group.sort()), self.counts.refused()) {
                (Some(count), _) => count.to_string(),
                (None, Some(_)) => known(list.rows(), list.goes_on()),
                (None, None) => String::new(),
            };
            Some(Listed {
                group,
                faces: list.rows().to_vec(),
                count,
                goes_on: list.goes_on(),
            })
        };
        self.groups().filter_map(listed).collect()
    }

    fn matching(&self) -> Vec<Listed> {
        let typed = self.filter.text();
        let text = typed.trim();
        let is_out = self.found.is_out(text);
        let every = self.found.finds(text, self.names());
        let every: Vec<Rc<Known>> = every
            .into_iter()
            .filter(|face| !face.is_linked())
            .map(|face| Rc::new(face.clone()))
            .collect();
        let of = |group: Group| {
            let faces = every.iter().filter(|face| face.group() == group);
            let faces: Vec<Rc<Known>> = faces.cloned().collect();
            let count = match is_out {
                true => String::new(),
                false => known(&faces, self.found.goes_on()),
            };
            Listed {
                group,
                count,
                goes_on: false,
                faces,
            }
        };
        self.groups().map(of).collect()
    }
}
