//! That one computer alone keeps the network, told to each owner of it once, while that computer still
//! works, with the guide to a second copy. A computer that only runs things here is no member and keeps
//! no copy, so none of those ends it; a second member does, and so does the owner who puts it away, on
//! each of their devices.
use files_sealed::settings::{self, Field, Kind, Write};
use ownership_role::ask::GroupWith;
use ownership_role::{WhichGroup, lists_any};
use validators_role::{Computer, Open, PageRequest, PageRows, WhichComputers, ask};
use view::Published;
use view::prelude::*;

use crate::Sidebar;

const HEARD: &str = "desk/one-computer-heard";

#[derive(Default)]
pub(crate) struct OneComputer {
    owns: Reread<bool>,
    keeps_it_alone: Reread<bool>,
    published: Published,
}

impl OneComputer {
    fn is_known(&self) -> bool {
        self.keeps_it_alone.ready() == Some(&true)
    }
}

pub(crate) fn field() -> Field {
    settings::field(HEARD, Kind::Flag)
}

/// Whether the first two of the network's computers are one that keeps it and at most one that left. One
/// that this build does not read may keep it.
fn is_the_only_one(first: PageRows<Open<Computer>>) -> bool {
    let has_left = |computer: &Open<Computer>| {
        let read = computer.read();
        read.is_some_and(|computer| !computer.is_a_member())
    };
    let keep_it = first.items.iter().filter(|computer| !has_left(computer));
    first.next.is_none() & (keep_it.count() == 1)
}

impl Sidebar {
    fn may_hear_of_one_computer(&self) -> bool {
        let has_heard = self.shared.value::<bool>(HEARD).unwrap_or_default();
        self.desk_is_the_readers() & !self.waits_for_its_desk() & !has_heard
    }

    pub(crate) fn follow_one_computer(&mut self, cx: &mut Context<Self>) {
        let hears = self.may_hear_of_one_computer();
        let Some(account) = self.reader.account.filter(|_| hears) else {
            self.one_computer = OneComputer::default();
            return;
        };
        cx.stand(
            self,
            |view| &mut view.one_computer.owns,
            GroupWith::listing(WhichGroup::Owners, account),
            lists_any,
            |_, _| {},
        );
        if self.one_computer.owns.ready() != Some(&true) {
            self.one_computer.keeps_it_alone = Reread::default();
            return;
        }
        cx.stand(
            self,
            |view| &mut view.one_computer.keeps_it_alone,
            ask::Computers {
                of: WhichComputers::All,
                page: PageRequest::first(2),
            },
            is_the_only_one,
            Self::follow_the_guide,
        );
    }

    fn follow_the_guide(&mut self, cx: &mut Context<Self>) {
        if self.one_computer.is_known() {
            cx.follow_publisher(self, |view| &mut view.one_computer.published);
        }
    }

    /// The guide to a second copy, while the reader is to hear that there is none.
    pub(crate) fn guide_to_a_second_copy(&self) -> Option<String> {
        let one_computer = Some(&self.one_computer).filter(|one| one.is_known())?;
        Some(one_computer.published.publisher()?.computers_guide())
    }

    pub(crate) fn heard_of_one_computer(&mut self, cx: &mut Context<Self>) {
        let heard = (HEARD.to_owned(), Some(settings::encode(&true)));
        self.share_edits(vec![(Write::Edit, vec![heard])], cx);
    }
}
