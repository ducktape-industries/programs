//! The pane that lists a reader's inboxes, over whose list they are on: how each person has theirs
//! stand, by address (`kept.rs` keeps it with their account), what is new in each, the names that
//! appeared under an ending, and the menu of one.
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Later;
use email_contract::{Appeared, COUNTED, Mailbox, MailboxId, Thread, ending};
use view::design::{self, Carries, Carrying, Lands, LetGo, Way};
use view::prelude::*;
use view::{Paged, Point};

use crate::pane::Pick;
use crate::route::{Listed, NEW, Route};
use crate::{Email, read};

/// What opens the pane, by one name whether the list has a head of its own or the page's.
pub(crate) const OPENS: &str = "email-page-open";
pub(crate) const FIND: &str = "email-find-address";
pub(crate) const ROWS: &str = "email-inboxes-rows";
pub(crate) const MENU: &str = "email-menu";
/// The control that says which address a new letter goes out from.
pub(crate) const FROM: &str = "email-from";
/// How many inboxes stand over the list where none is pinned.
const FIRST: usize = 3;

/// Whether an address is an ending, whose mail comes to many.
pub(crate) fn is_an_ending(address: &str) -> bool {
    ending(address) == Some(address)
}

/// How addresses stand: those pinned, and the others, each in the order its reader put them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arranged {
    pub(crate) pinned: Vec<String>,
    pub(crate) order: Vec<String>,
}

impl Arranged {
    /// These addresses as they stand by it, one it has no place for after those it has.
    fn over(&self, addresses: impl Iterator<Item = String>) -> Arranged {
        let place = |address: &String| {
            let place = self.order.iter().position(|it| it == address);
            place.unwrap_or(usize::MAX)
        };
        let mut order: Vec<String> = addresses.filter(|it| !self.pinned.contains(it)).collect();
        order.sort_by_key(place);
        Arranged {
            pinned: self.pinned.clone(),
            order,
        }
    }

    fn without(&self, address: &str) -> Arranged {
        let mut left = self.clone();
        for list in [&mut left.pinned, &mut left.order] {
            list.retain(|it| it != address);
        }
        left
    }

    fn pins(&self, address: &str) -> Arranged {
        let mut to = self.without(address);
        to.pinned.push(address.to_owned());
        to
    }

    fn unpins(&self, address: &str) -> Arranged {
        let mut to = self.without(address);
        to.order.insert(0, address.to_owned());
        to
    }

    /// With an address put by another, which may stand among the pinned ones; none where that moves
    /// nothing.
    fn moves(&self, address: &str, over: &str, lands: Lands) -> Option<Arranged> {
        let mut to = self.without(address);
        let place = |list: &[String]| list.iter().position(|it| it == over);
        let (list, at) = match place(&to.pinned) {
            Some(at) => (&mut to.pinned, at),
            None => {
                let at = place(&to.order)?;
                (&mut to.order, at)
            }
        };
        list.insert(at + usize::from(lands == Lands::Below), address.to_owned());
        (to != *self).then_some(to)
    }
}

/// The addresses that appeared under an ending, the one with the newest mail first.
pub(crate) struct Names {
    pub(crate) rows: Paged<Appeared, Names>,
}

impl Names {
    fn of(ending: MailboxId, cx: &mut Context<Self>) -> Self {
        Self {
            rows: Paged::new(
                move |reading, after| read::names(reading.host(), ending, after),
                |names: &mut Self| Some(&mut names.rows),
                cx,
            ),
        }
    }

    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        self.rows.more(cx);
        cx.notify();
    }
}

/// What a menu is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Inbox {
        mailbox: MailboxId,
        address: String,
        /// The ending it appeared under, where it is a name read there.
        ending: Option<MailboxId>,
    },
    /// The address a new letter goes out from.
    From,
}

/// A menu that is open: at the pointer, or once its control says where it is, under that.
pub(crate) struct Menu {
    pub(crate) of: Of,
    pub(crate) at: Option<Point<Pixels>>,
    pub(crate) active: usize,
}

/// What a line of an inbox's menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Does {
    Pin,
    Unpin,
    Move(Way),
    Details,
}

/// The pane as it stands.
#[derive(Default)]
pub(crate) struct Pane {
    /// How deep the page was it was opened over, while it is open.
    pub(crate) over: Option<usize>,
    pub(crate) finds: TextField,
    pub(crate) unfolded: BTreeSet<MailboxId>,
    pub(crate) names: BTreeMap<MailboxId, Entity<Names>>,
    /// The line the keys came to.
    pub(crate) picked: Option<Pick>,
    pub(crate) carrying: Carrying<String>,
}

impl Pane {
    pub(crate) fn is_open(&self) -> bool {
        self.over.is_some()
    }
}

/// One of the lists that stand over the one that is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tab {
    pub(crate) of: Option<MailboxId>,
    pub(crate) said: String,
}

fn before_the_at(address: &str) -> &str {
    address.rsplit_once('@').map_or(address, |(name, _)| name)
}

impl Email {
    /// The addresses its reader reads that are none of an ending's, pinned ones first.
    pub(crate) fn stand(&self) -> Arranged {
        let mine = self.mine().map(|mailbox| mailbox.address.clone());
        self.arranged()
            .over(mine.filter(|address| !is_an_ending(address)))
    }

    pub(crate) fn inbox_at(&self, address: &str) -> Option<&Mailbox> {
        let pinned = self.pinned.ready().into_iter().flatten();
        let mut read = self.mine().chain(pinned.filter(|it| self.reads(it)));
        read.find(|mailbox| mailbox.address == address)
    }

    pub(crate) fn endings(&self) -> impl Iterator<Item = &Mailbox> {
        self.mine().filter(|mailbox| is_an_ending(&mailbox.address))
    }

    /// An address as its reader tells it from their others: by its name alone where no other has it.
    pub(crate) fn short(&self, address: &str) -> String {
        let name = before_the_at(address);
        let its_like = |other: &&Mailbox| before_the_at(&other.address) == name;
        match self.mine().filter(its_like).count() > 1 {
            true => address.to_owned(),
            false => name.to_owned(),
        }
    }

    /// The one address its reader reads, where all their mail is that one's.
    pub(crate) fn only_one(&self) -> Option<&Mailbox> {
        let mut mine = self.mine();
        mine.next().filter(|_| mine.next().is_none())
    }

    /// Whether the list's title opens a pane of inboxes: there is another one, there are names under
    /// the only one, or there is the way to them all.
    pub(crate) fn has_a_pane(&self) -> bool {
        let only = self.only_one();
        only.is_none_or(|only| is_an_ending(&only.address)) || self.owns()
    }

    /// The lists a press leads to from the open one: all of them as one, those pinned or the first few,
    /// each ending, and the open one where it is none of these.
    pub(crate) fn tabs(&self) -> Vec<Tab> {
        if self
            .only_one()
            .is_some_and(|only| self.listed.of.is_none_or(|of| of == only.id))
        {
            let (of, said) = (None, say!(inbox).to_owned());
            return vec![Tab { of, said }];
        }
        let stand = self.stand();
        let few = match stand.pinned.is_empty() {
            true => stand.order.iter().take(FIRST).collect::<Vec<_>>(),
            false => stand.pinned.iter().collect(),
        };
        let few = few.into_iter().filter_map(|address| self.inbox_at(address));
        let mut of_each: Vec<&Mailbox> = few.chain(self.endings()).collect();
        let open = self.listed.of.and_then(|of| self.mailbox(of));
        of_each.extend(open.filter(|open| of_each.iter().all(|it| it.id != open.id)));
        let all = Tab {
            of: None,
            said: say!(all).to_owned(),
        };
        let of_each = of_each.into_iter().map(|mailbox| Tab {
            of: Some(mailbox.id),
            said: self.short(&mailbox.address),
        });
        std::iter::once(all).chain(of_each).collect()
    }

    /// Whose mail the list holds, in words.
    pub(crate) fn list_said(&self) -> String {
        let only = self.only_one().filter(|_| self.listed.of.is_none());
        let of = self.listed.of.and_then(|of| self.mailbox(of)).or(only);
        of.map_or_else(|| say!(all_inboxes).to_owned(), |of| of.address.clone())
    }

    /// The addresses a letter may go out from, in the order its reader put them.
    pub(crate) fn writes_from(&self) -> Vec<&Mailbox> {
        let stand = self.stand();
        let addresses = stand.pinned.iter().chain(&stand.order);
        let written_from: Vec<_> = addresses.filter_map(|it| self.inbox_at(it)).collect();
        match written_from.is_empty() {
            true => self.endings().collect(),
            false => written_from,
        }
    }

    /// Whether a letter may go out from an address, as far as this device was told of it.
    fn may_write_from(&self, id: MailboxId) -> bool {
        match self.mailbox(id) {
            Some(at) => self.reads(at) && !is_an_ending(&at.address),
            None => self.route.mailbox() != Some(id) || self.is_reading_addresses(),
        }
    }

    /// Where a new letter is written from here: at the address of the one that waits unsent, else at the
    /// open one, else at the first.
    pub(crate) fn new_mail(&self) -> Option<Route> {
        let unsent = self.drafts.get(NEW).filter(|draft| !draft.is_untouched());
        let unsent = unsent.and_then(|draft| draft.from);
        let open = self.listed.of.filter(|of| self.mailbox(*of).is_some());
        let mut here = [unsent, open].into_iter().flatten();
        let here = here.find(|id| self.may_write_from(*id));
        let from = here.or_else(|| self.writes_from().first().map(|first| first.id))?;
        Some(Route::Write(from, None))
    }

    /// Has the new letter go out from another address.
    pub(crate) fn write_from(&mut self, mailbox: MailboxId, cx: &mut Context<Self>) {
        self.menu = None;
        self.visits.replaces();
        self.go(Route::Write(mailbox, None), cx);
    }

    /// How many threads of an address its reader has still to see.
    pub(crate) fn unread_in(&self, mailbox: MailboxId) -> u64 {
        let counts = self.unread.ready();
        let count = counts.and_then(|counts| counts.get(&mailbox));
        count.copied().unwrap_or_default()
    }

    pub(crate) fn unread_in_all(&self) -> u64 {
        self.mine().map(|mailbox| self.unread_in(mailbox.id)).sum()
    }

    fn counts_of(&self) -> Vec<MailboxId> {
        let pinned = self.pinned.ready().into_iter().flatten();
        let names = self.pane.names.values().flat_map(|names| {
            let names = names.get();
            let rows = names.rows.rows().iter().map(|name| name.mailbox);
            rows.collect::<Vec<_>>()
        });
        let mine = self.mine().chain(pinned).map(|mailbox| mailbox.id);
        let all: BTreeSet<MailboxId> = mine.chain(names).collect();
        all.into_iter().collect()
    }

    /// Counts what is new in each inbox that is shown, once more where another one is.
    pub(crate) fn counts(&mut self, cx: &mut Context<Self>) {
        let of = self.counts_of();
        if self.counted != of {
            self.counted = of;
            self.count(cx);
        }
    }

    fn count(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account() else {
            return;
        };
        let of = self.counted.clone();
        cx.reread(
            self,
            |view| &mut view.unread,
            move |_, reading| read::unread(reading.host(), me, of),
            Self::count,
        );
    }

    /// Reads the pinned addresses no list of addresses holds: names that appeared under an ending.
    pub(crate) fn read_pinned(&mut self, cx: &mut Context<Self>) {
        if self.addresses.ready().is_none() {
            return;
        }
        let is_listed = |address: &&String| self.mine().any(|it| it.address == **address);
        let pinned = self.arranged().pinned.into_iter();
        let names: Vec<String> = pinned.filter(|it| !is_listed(&it)).collect();
        if names.is_empty() {
            self.pinned = Reread::default();
            return self.counts(cx);
        }
        cx.reread_then(
            self,
            |view| &mut view.pinned,
            move |_, reading| read::at(reading.host(), names),
            Self::read_pinned,
            Self::counts,
        );
    }

    /// Opens or closes the pane, and gives the keys to its lines or back to what opened it.
    pub(crate) fn show_inboxes(
        &mut self,
        is_open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        (self.pane.over, self.pane.picked) = (is_open.then(|| self.depth()), None);
        self.pane.finds.reset("");
        self.names_are_shown(cx);
        let has_lines = !self.shared.loading() && !self.pane_picks().is_empty();
        match (is_open, has_lines) {
            (true, true) => window.focus(ROWS),
            (true, false) => {}
            (false, _) => window.focus(OPENS),
        }
        cx.notify();
    }

    pub(crate) fn finds_address(&mut self, cx: &mut Context<Self>) {
        self.names_are_shown(cx);
        cx.notify();
    }

    pub(crate) fn unfold(&mut self, ending: MailboxId, cx: &mut Context<Self>) {
        if !self.pane.unfolded.remove(&ending) {
            self.pane.unfolded.insert(ending);
        }
        self.names_are_shown(cx);
        cx.notify();
    }

    pub(crate) fn is_unfolded(&self, ending: MailboxId) -> bool {
        self.pane.unfolded.contains(&ending) | self.is_finding_address()
    }

    pub(crate) fn is_finding_address(&self) -> bool {
        !self.pane.finds.text().trim().is_empty()
    }

    pub(crate) fn is_found(&self, address: &str) -> bool {
        let sought = self.pane.finds.text().trim().to_lowercase();
        address.contains(&sought)
    }

    /// Reads the names under each ending that is open in the pane.
    pub(crate) fn names_are_shown(&mut self, cx: &mut Context<Self>) {
        let endings: Vec<MailboxId> = self.endings().map(|ending| ending.id).collect();
        let is_shown = |ending: &MailboxId| self.pane.is_open() && self.is_unfolded(*ending);
        let shown: Vec<MailboxId> = endings.into_iter().filter(is_shown).collect();
        self.pane.names.retain(|ending, _| shown.contains(ending));
        for ending in shown {
            if self.pane.names.contains_key(&ending) {
                continue;
            }
            let names = cx.new(|cx| Names::of(ending, cx));
            cx.observe(&names, |view, _, cx| view.counts(cx)).detach();
            self.pane.names.insert(ending, names);
        }
        self.counts(cx);
    }

    /// Goes to a list from the pane or from the tabs.
    pub(crate) fn open_list(&mut self, listed: Listed, cx: &mut Context<Self>) {
        self.pane.over = None;
        self.go(listed.route(), cx);
        self.names_are_shown(cx);
    }

    /// Has a name under an ending stand by what its ending says until it is read itself.
    pub(crate) fn names_it(&mut self, (id, address): (MailboxId, &str), ending: MailboxId) {
        let Some(ending) = self.mailbox(ending).cloned() else {
            return;
        };
        let named = Mailbox {
            id,
            address: address.to_owned(),
            within: Later(Some(ending.id)),
            ..ending
        };
        self.named = Loadable::Ready(Some(named)).into();
    }

    pub(crate) fn names_the_address_of(&mut self, thread: &Thread) {
        let is_known = self.mailbox(thread.mailbox).is_some();
        if let Some(ending) = thread.within.0.filter(|_| !is_known) {
            self.names_it((thread.mailbox, &thread.address.0), ending);
        }
    }

    pub(crate) fn opens_menu(
        &mut self,
        of: Of,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(MENU);
        }
        self.menu = Some(Menu { of, at, active: 0 });
        cx.notify();
    }

    pub(crate) fn places_menu(
        &mut self,
        under: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(menu) = self.menu.as_mut().filter(|menu| menu.at.is_none()) {
            menu.at = Some(under.bottom_left());
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn moves_in_menu(&mut self, to: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.active = to;
            cx.notify();
        }
    }

    pub(crate) fn closes_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        window.focus(match menu.of {
            Of::Inbox { .. } => ROWS,
            Of::From => FROM,
        });
        cx.notify();
    }

    /// What the menu of an inbox offers: its place among the others is its own to change, and a name
    /// under an ending has one only while it is pinned.
    pub(crate) fn offers(&self, address: &str) -> Vec<Does> {
        let is_pinned = self.arranged().pinned.iter().any(|it| it == address);
        let pins = match is_pinned {
            true => Does::Unpin,
            false => Does::Pin,
        };
        let moves = [Way::Up, Way::Down].into_iter().filter(|way| {
            let beside = design::place_beside(self, &address.to_owned(), *way);
            beside.is_some()
        });
        let pins = (!is_an_ending(address)).then_some(pins);
        let its_place = pins.into_iter().chain(moves.map(Does::Move));
        its_place.chain([Does::Details]).collect()
    }

    /// Does what a line of an inbox's menu says.
    pub(crate) fn does(&mut self, does: Does, window: &mut Window, cx: &mut Context<Self>) {
        let of = self.menu.as_ref().map(|menu| menu.of.clone());
        self.closes_menu(window, cx);
        let Some(Of::Inbox {
            mailbox,
            address,
            ending,
        }) = of
        else {
            return;
        };
        match does {
            Does::Pin => self.arrange(self.stand().pins(&address), cx),
            Does::Unpin => self.arrange(self.stand().unpins(&address), cx),
            Does::Move(way) => design::moves_beside(self, address, way, window, cx),
            Does::Details => {
                if let Some(ending) = ending {
                    self.names_it((mailbox, &address), ending);
                }
                self.go(Route::People(mailbox), cx);
            }
        }
    }
}

/// A count as a list says it, where the network counts no further.
pub(crate) fn counted(count: u64) -> Option<String> {
    match count {
        0 => None,
        count if count >= COUNTED => Some(format!("{}+", COUNTED - 1)),
        count => Some(count.to_string()),
    }
}

impl Carries for Email {
    type Row = String;
    type Place = Arranged;

    fn carrying(&self) -> &Carrying<String> {
        &self.pane.carrying
    }

    fn carrying_mut(&mut self) -> &mut Carrying<String> {
        &mut self.pane.carrying
    }

    fn carries(&self, address: &String) -> bool {
        let stand = self.stand();
        stand.pinned.contains(address) | stand.order.contains(address)
    }

    fn lands(&self, address: &String, over: &String, share_down: f32) -> Option<(String, Lands)> {
        let lands = match share_down < 0.5 {
            true => Lands::Above,
            false => Lands::Below,
        };
        let to = (over.clone(), lands);
        self.new_place(address, &to).map(|_| to)
    }

    fn new_place(&self, address: &String, (over, lands): &(String, Lands)) -> Option<Arranged> {
        self.stand().moves(address, over, *lands)
    }

    fn called(&self, address: &String) -> String {
        address.clone()
    }

    fn let_go(&mut self, carried: LetGo<String>, _: &mut Window, cx: &mut Context<Self>) {
        let to = self
            .stand()
            .moves(&carried.row, &carried.over, carried.lands);
        if let Some(to) = to {
            self.arrange(to, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Arranged, Lands};

    fn stands(pinned: &[&str], order: &[&str]) -> Arranged {
        let owned = |list: &[&str]| list.iter().map(|it| (*it).to_owned()).collect();
        Arranged {
            pinned: owned(pinned),
            order: owned(order),
        }
    }

    #[test]
    fn addresses_stand_as_their_reader_put_them_and_a_new_one_last() {
        let kept = stands(&["ops"], &["quack", "eddy", "gone"]);
        let read = ["eddy", "ops", "press", "quack"].map(str::to_owned);
        let stand = kept.over(read.into_iter());
        assert_eq!(stand, stands(&["ops"], &["quack", "eddy", "press"]));
    }

    #[test]
    fn an_address_moves_by_another_and_is_pinned_where_that_one_is() {
        let stand = stands(&["ops"], &["quack", "eddy"]);
        let moved = |address, over, lands| stand.moves(address, over, lands);
        let above = Some(stands(&["ops"], &["eddy", "quack"]));
        assert_eq!(moved("eddy", "quack", Lands::Above), above);
        assert_eq!(moved("quack", "eddy", Lands::Below), above);
        assert_eq!(
            moved("eddy", "ops", Lands::Below),
            Some(stands(&["ops", "eddy"], &["quack"]))
        );
        assert_eq!(
            moved("ops", "quack", Lands::Below),
            Some(stands(&[], &["quack", "ops", "eddy"]))
        );
        assert_eq!(moved("eddy", "quack", Lands::Below), None, "it is there");
        assert_eq!(moved("eddy", "eddy", Lands::Above), None);
    }

    #[test]
    fn a_pin_is_the_last_of_the_pinned_and_one_taken_off_stands_right_under_them() {
        let stand = stands(&["ops"], &["quack", "eddy"]);
        let pinned = stand.pins("eddy");
        assert_eq!(pinned, stands(&["ops", "eddy"], &["quack"]));
        assert_eq!(pinned.unpins("ops"), stands(&["eddy"], &["ops", "quack"]));
    }
}
