//! The notices Desk raises rows from, read by the one window that files them for this reader: a
//! page at a time after the last one Desk read, each raised where it still stands and is worded,
//! and how far this device has shown them told back. It is all let go once this window files none.
use futures::future::join_all;
use notifications_contract::{Change, Filed, Notice, PageRequest, PageResponse};
use view::Task;
use view::host::unanswered;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::{Sidebar, model, notifier};

#[derive(Default)]
pub(crate) struct Notices {
    page: Reread<(Vec<Notice>, bool)>,
    head: Reread<u64>,
    received: Reread<Option<u64>>,
    filing: Option<Task<()>>,
    telling: Option<Task<()>>,
}

impl Notices {
    pub(crate) fn let_go_of_the_page(&mut self) {
        self.filing = None;
    }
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
        let Some(ask) = self.notices_ask() else {
            return self.read_head(cx);
        };
        cx.stand(
            self,
            |view| &mut view.notices.page,
            ask,
            notice_page,
            Self::notices_landed,
        );
    }

    fn notices_ask(&self) -> Option<notifications_contract::ask::Notices> {
        Some(notifications_contract::ask::Notices {
            recipient: self.reader.account?,
            after: self.desk.rows.noticed?,
            page: PageRequest::default(),
        })
    }

    fn read_head(&mut self, cx: &mut Context<Self>) {
        cx.stand(
            self,
            |view| &mut view.notices.head,
            notifications_contract::ask::Head,
            |head| head,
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

    fn notices_landed(&mut self, cx: &mut Context<Self>) {
        let is_the_page_before = self.notices.page.refused().is_some();
        let page = self.notices.page.ready().filter(|_| !is_the_page_before);
        let Some(((notices, last), account)) = page.cloned().zip(self.reader.account) else {
            return;
        };
        let catching_up = !self.desk.rows.caught_up;
        let read = notices.last().map(|notice| notice.change.seq);
        let raising: Vec<Change> = (notices.into_iter())
            .filter(|notice| model::told_the_person(notice, catching_up))
            .map(|notice| notice.change)
            .collect();
        let host = cx.host();
        let filing = cx.spawn(async move |this, cx| {
            let raising = match catching_up {
                true => still_standing(&host, account, raising).await,
                false => Some(raising),
            };
            let Some(raising) = raising else {
                return;
            };
            let Some(mut worded) = worded(&host, &raising).await else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                worded.retain(|filed| !view.tidy_holds(filed));
                let writes = view.desk.rows.noticed(&view.slot.windows, read, &worded);
                view.write(writes, cx);
                view.desk.rows.caught_up |= last;
                view.follow_shared_point(cx);
            });
        });
        self.notices.filing = Some(filing);
    }

    fn follow_received(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.notices.received,
            notifications_contract::ask::Received { account },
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
        let op = notifications_contract::Op::Received { through };
        let sent = (cx.host().unfelt()).ask::<Submit<notifications_contract::Contract>>(op);
        cx.land(sent, |_, sent, cx| match sent {
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                cx.log_refused("telling the notices received", &refusal)
            }
            Ok(_) => {}
        })
        .detach();
    }
}

async fn still_standing(host: &Host, account: u64, changes: Vec<Change>) -> Option<Vec<Change>> {
    let seqs = changes.iter().map(|change| change.seq).collect();
    match notifier::standing(host, account, seqs).await {
        Ok(standing) => Some(
            (changes.into_iter())
                .filter(|change| standing.contains(&change.seq))
                .collect(),
        ),
        Err(failed) if unanswered(&failed) => {
            host.log(format!(
                "Sidebar: Desk keeps its place in the notices: {failed}"
            ));
            None
        }
        Err(refused) => {
            host.log(format!(
                "Sidebar: Desk raised none of a page it caught up on: {refused}"
            ));
            Some(Vec::new())
        }
    }
}

async fn worded(host: &Host, changes: &[Change]) -> Option<Vec<Filed>> {
    let asked = changes
        .iter()
        .map(|change| notifier::words_of(host, change));
    let mut worded = Vec::new();
    for (change, words) in changes.iter().zip(join_all(asked).await) {
        match words {
            Ok(Some(words)) => worded.extend(words.filed),
            Ok(None) => {}
            Err(failed) if unanswered(&failed) => {
                host.log(format!(
                    "Sidebar: Desk keeps its place in the notices: {failed}"
                ));
                return None;
            }
            Err(refused) => host.log(format!(
                "Sidebar: Desk passed notice {}: {refused}",
                change.seq
            )),
        }
    }
    Some(worded)
}

fn notice_page(page: PageResponse<Notice>) -> (Vec<Notice>, bool) {
    (page.items, page.next.is_none())
}
