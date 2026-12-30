//! The notices Desk raises rows from, read by the one window that files them for this reader: a
//! page at a time after the last one Desk read, each finished and with words only while it stands,
//! and how far this device has shown them told back. It is all let go once this window files none.
use notifications_trait::ToldPage;
use notifications_trait::ask::Told;
use notifier_trait::Filed;
use view::Task;
use view::methods::Submitted;
use view::prelude::*;

use crate::{Sidebar, model, notifier};

#[derive(Default)]
pub(crate) struct Notices {
    page: Reread<ToldPage>,
    head: Reread<u64>,
    received: Reread<Option<u64>>,
    telling: Option<Task<()>>,
}

impl Sidebar {
    pub(crate) fn files_notices(&self) -> bool {
        self.desk_ready()
            & self.shared.settled()
            & self.desk.rows.heard_renames
            & self.reader.account.is_some()
            & self.files_here()
    }

    pub(crate) fn files_here(&self) -> bool {
        model::filer(&self.slot.windows) == Some(self.slot.windows.here)
    }

    pub(crate) fn follow_notices(&mut self, cx: &mut Context<Self>) {
        if !self.files_notices() {
            self.notices = Notices::default();
            return;
        }
        self.follow_received(cx);
        let (Some(account), after) = (self.reader.account, self.desk.rows.noticed) else {
            return;
        };
        if after.is_none() {
            return self.read_head(account, cx);
        }
        let ask = Told {
            account,
            after,
            limit: None,
        };
        cx.stand(
            self,
            |view| &mut view.notices.page,
            ask,
            |page| page,
            Self::notices_landed,
        );
    }

    fn read_head(&mut self, account: u64, cx: &mut Context<Self>) {
        cx.stand(
            self,
            |view| &mut view.notices.head,
            Told {
                account,
                after: None,
                limit: Some(1),
            },
            |standing| standing.through,
            Self::head_landed,
        );
    }

    fn head_landed(&mut self, cx: &mut Context<Self>) {
        let head = &self.notices.head;
        if let Some(refused) = head.failed().or(head.refused()) {
            return cx.log_refused("the newest notice", refused);
        }
        let Some(head) = head.ready().copied() else {
            return;
        };
        self.notices.head = Reread::default();
        let writes = self.desk.rows.started(head);
        self.write(writes, cx);
        self.desk.rows.caught_up = true;
        self.follow_shared_point(cx);
        cx.notify();
    }

    /// Desk's place moves on with a page that told something or has more behind it: one of quiet
    /// notices alone moves nothing.
    fn notices_landed(&mut self, cx: &mut Context<Self>) {
        let is_the_page_before = self.notices.page.refused().is_some();
        let page = self.notices.page.ready().filter(|_| !is_the_page_before);
        let Some(page) = page.cloned() else {
            return;
        };
        let catching_up = !self.desk.rows.caught_up;
        let goes_on = page.more | !page.items.is_empty();
        let filed: Vec<Filed> = (page.items.into_iter())
            .filter_map(notifier::finished)
            .filter(|told| model::told_the_person(&told.notice, catching_up))
            .filter_map(|told| told.words?.filed)
            .filter(|filed| !self.tidy_holds(filed))
            .collect();
        let read = goes_on.then_some(page.through);
        let writes = (self.desk.rows).noticed(&self.slot.windows, read, &filed);
        self.write_filed(writes, cx);
        self.desk.rows.caught_up |= !page.more;
        self.follow_shared_point(cx);
        cx.notify();
    }

    fn follow_received(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.notices.received,
            notifications_trait::ask::Received { account },
            |received| received,
            Self::tell_received,
        );
    }

    pub(crate) fn tell_received(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        let store = cx.store();
        let shown = async move {
            let shown = store.get::<u64>(&notifier::shown_key(account)).await;
            Ok::<_, Error>(shown.ok().flatten())
        };
        self.notices.telling = Some(cx.land(shown, |view, shown, cx| {
            let Some(shown) = shown.ok().flatten() else {
                return;
            };
            let received = view.notices.received.ready();
            if received.is_some_and(|received| *received < Some(shown)) {
                view.send_received(shown, cx);
            }
        }));
    }

    fn send_received(&mut self, through: u64, cx: &mut Context<Self>) {
        let host = cx.host().unfelt();
        let sent = host.send(notifications_trait::act::Received { through });
        cx.land(sent, |_, sent, cx| match sent {
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                cx.log_refused("telling the notices received", &refusal)
            }
            Ok(_) => {}
        })
        .detach();
    }
}
