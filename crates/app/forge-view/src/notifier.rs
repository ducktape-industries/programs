//! Forge's notifier: what forge hands the host's notification centre, from
//! the reviews forge says each reader is asked for (`Query::ReviewRequests`),
//! asked again only when a forge block can have moved them.
// One notice, "<author> asks for your review", for a change that asks the reader's
// review at its head. Its body is the change, `<repo> #<n>: <title>`; its tag
// the change, `<repo>#<n>`; its link the change. No badge: the Changes tab's
// "Needs my judgment" is where the reader looks. Replies are chat's to tell.
//
// This is forge's NOTIFIER: the host runs it once per network, whether or
// not a forge pane is open, for the session's account or for each account
// `recipient.list` names. A change a pane shows on screen (`host.screen`)
// is in front of the reader: nothing about it is announced.
//
// What it announced it keeps under `asked/<signer>`: the changes that asked.
// A run that starts posts, once, what moved while nothing ran; the very first
// run on a device has nothing kept, and what the reader is asked for then is
// history, not news. A change that stops asking (reviewed, merged, closed) drops
// out and its notice is taken down (`notify.seen`), so a push that asks again is
// announced again. Until then the notice waits on the reader (`attention`).
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use forge_contract::{ChangeSummary, PageRequest, Principal, Query, Reply};
use view::host::{all_pages, malformed};
use view::methods::{AnswerItemsOf, ItemsOfAnswer, RecipientList, WatchItemsOfAsks, refusal};
use view::prelude::*;
use view::{Entity, Notifier, store};

type Ask = view::methods::Query<forge_contract::Contract>;
type Who = view::methods::Query<identity_contract::Contract>;

fn asked_key(signer: &str) -> String {
    format!("asked/{signer}")
}

/// Forge's notifier: a reader for each account it tells.
#[derive(Default)]
pub struct ForgeNotices {
    fanned: bool,
    screen: Rc<BTreeSet<(String, u64)>>,
    readers: BTreeMap<(String, Option<u64>), Entity<Reader>>,
}

/// One account's review requests and what was announced of them.
#[derive(Default)]
pub(crate) struct Reader {
    host: Host,
    session: Session,
    run: u64,
    announced: Option<Option<BTreeSet<String>>>,
    asked: Option<Vec<ChangeSummary>>,
    reading: bool,
    again: bool,
    screen: Rc<BTreeSet<(String, u64)>>,
}

impl Notifier for ForgeNotices {
    const NAME: &'static str = "Forge";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Notify,
        Capability::Store,
        Capability::Recipient,
    ];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) if !notices.fanned => notices.seat(vec![session], cx),
            Ok(_) => {}
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<RecipientList>((), |notices, recipients, cx| match recipients {
            Ok(recipients) => {
                if !notices.fanned {
                    notices.fanned = true;
                    notices.readers.clear();
                }
                let recipients = (recipients.into_iter())
                    .filter(|recipient| recipient.account.is_some())
                    .collect();
                notices.seat(recipients, cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the recipients", &refused),
        })
        .detach();
        cx.follow::<WatchItemsOfAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                if let Some(answer) = ItemsOfAnswer::to(&asked, &crate::navigate::item_of) {
                    cx.host().notify::<AnswerItemsOf>(answer);
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the item asks", &refused),
        })
        .detach();
        let requests = forge_contract::ask::ReviewRequests {
            principal: Principal::Account(0),
            page: PageRequest::every(),
        };
        cx.follow_reads::<forge_contract::Contract>(
            &[&requests],
            |notices, change, cx| match change {
                Ok(change) => {
                    let change = change.as_ref();
                    notices.each_reader(cx, |reader, cx| {
                        let touched = reader.asked_query().is_some_and(|query| {
                            change.is_none_or(|change| {
                                change.touches::<forge_contract::Contract, _>(&query)
                            })
                        });
                        if touched {
                            reader.read(cx);
                        }
                    });
                }
                Err(refusal) => log_refused(cx, "forge's live heads", &refusal),
            },
        )
        .detach();
        cx.follow::<HostScreen>((), |notices, routes, cx| match routes {
            Ok(routes) => {
                notices.screen =
                    Rc::new(routes.iter().filter_map(|route| on_screen(route)).collect());
                let screen = notices.screen.clone();
                notices.each_reader(cx, |reader, cx| {
                    reader.screen = screen.clone();
                    reader.settle(cx);
                });
            }
            Err(refusal) => log_refused(cx, "the screen", &refusal),
        })
        .detach();
        Self::default()
    }
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", ForgeNotices::NAME));
}

fn on_screen(route: &str) -> Option<(String, u64)> {
    let segments: Vec<String> = route.split('/').map(str::to_owned).collect();
    forge_contract::change_link(&segments)
}

impl ForgeNotices {
    fn each_reader(
        &self,
        cx: &mut Context<Self>,
        mut each: impl FnMut(&mut Reader, &mut Context<Reader>),
    ) {
        for reader in self.readers.values() {
            reader.update(cx, |reader, cx| each(reader, cx));
        }
    }

    fn seat(&mut self, sessions: Vec<Session>, cx: &mut Context<Self>) {
        let wanted: BTreeMap<(String, Option<u64>), Session> = sessions
            .into_iter()
            .map(|session| ((session.signer.clone(), session.account), session))
            .collect();
        self.readers.retain(|seat, _| wanted.contains_key(seat));
        for (seat, session) in wanted {
            let reader = match self.readers.get(&seat) {
                Some(reader) => reader.clone(),
                None => {
                    let host = match (self.fanned, session.account) {
                        (true, Some(account)) => cx.host().for_recipient(account),
                        _ => cx.host(),
                    };
                    let screen = self.screen.clone();
                    let reader = cx.new(|_| Reader {
                        host,
                        screen,
                        ..Reader::default()
                    });
                    self.readers.insert(seat, reader.clone());
                    reader
                }
            };
            reader.update(cx, |reader, cx| reader.session_changed(session, cx));
        }
    }
}

impl Reader {
    fn me(&self) -> Option<Principal> {
        Principal::writer(self.session.account)
    }

    fn asked_query(&self) -> Option<Query> {
        Some(Query::ReviewRequests {
            principal: self.me()?,
            page: PageRequest::every(),
        })
    }

    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        if !next.begins_after(&self.session) {
            return;
        }
        *self = Self {
            host: self.host.clone(),
            session: next,
            run: self.run + 1,
            screen: std::mem::take(&mut self.screen),
            ..Self::default()
        };
        if !self.session.connected || self.me().is_none() {
            return;
        }
        let kept = store::get::<BTreeSet<String>>(&self.host, &asked_key(&self.session.signer));
        let run = self.run;
        cx.land(kept, move |reader, kept, cx| {
            if reader.run != run {
                return;
            }
            let kept = kept.unwrap_or_else(|refusal| {
                log_refused(cx, "what was announced", &refusal);
                None
            });
            reader.announced = Some(kept);
            reader.settle(cx);
        })
        .detach();
        self.read(cx);
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.me() else { return };
        if std::mem::replace(&mut self.reading, true) {
            self.again = true;
            return;
        }
        let host = self.host.clone();
        let asked = all_pages(move |after| {
            let ask = host.ask::<Ask>(Query::ReviewRequests {
                principal: me.clone(),
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            });
            async move {
                match ask.await? {
                    Reply::ReviewRequests { page, .. } => Ok((page.items, page.next)),
                    _ => Err(malformed(
                        "forge answered review requests with another reply".into(),
                    )),
                }
            }
        });
        let run = self.run;
        cx.land(asked, move |reader, asked, cx| {
            if reader.run != run {
                return;
            }
            reader.reading = false;
            match asked {
                Ok(asked) => {
                    reader.asked = Some(asked);
                    reader.settle(cx);
                }
                Err(refusal) => log_refused(cx, "the reviews the reader is asked for", &refusal),
            }
            if std::mem::take(&mut reader.again) {
                reader.read(cx);
            }
        })
        .detach();
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        let (Some(asked), Some(kept)) = (&self.asked, &self.announced) else {
            return;
        };
        let first = kept.is_none();
        let mut announced = BTreeSet::new();
        let mut posts = Vec::new();
        for change in asked {
            let key = tag(&change.repo, change.n);
            let was = kept.as_ref().is_some_and(|kept| kept.contains(&key));
            announced.insert(key);
            let shown = self.screen.contains(&(change.repo.clone(), change.n));
            let quiet = first || shown || was;
            if !quiet {
                let author = match change.author {
                    Principal::Account(number) => Some(number),
                    _ => None,
                };
                posts.push((self.notice(change), author));
            }
        }
        let settled: Vec<String> = kept
            .iter()
            .flatten()
            .filter(|key| !announced.contains(*key))
            .cloned()
            .collect();
        let moved = Some(&announced) != kept.as_ref();
        self.announced = Some(Some(announced));
        for (post, author) in posts {
            self.post(post, author, cx);
        }
        for key in settled {
            self.host.notify::<view::methods::NotifySeen>(key);
        }
        if moved && let Some(Some(announced)) = &self.announced {
            store::set(
                &self.host,
                &asked_key(&self.session.signer),
                Some(announced),
            );
        }
    }

    fn post(&self, post: Notification, author: Option<u64>, cx: &mut Context<Self>) {
        let Some(number) = author else {
            self.host.notify::<NotifyPost>(post);
            return;
        };
        let asked = self
            .host
            .ask::<Who>(identity_contract::Query::Profile { number });
        let (run, tag) = (self.run, post.tag.clone());
        cx.land(asked, move |reader, profile, _| {
            let standing = matches!(&reader.announced, Some(Some(asked)) if asked.contains(&tag));
            if reader.run != run || !standing {
                return;
            }
            let who = match profile {
                Ok(identity_contract::Reply::Profile(Some(profile))) => profile.name,
                _ => format!("account {number}"),
            };
            reader.host.notify::<NotifyPost>(Notification {
                title: format!("{who} asks for your review"),
                ..post
            });
        })
        .detach();
    }

    fn notice(&self, change: &ChangeSummary) -> Notification {
        let n = change.n.to_string();
        let segments: Vec<&str> = forge_contract::repo_segments(&change.repo)
            .into_iter()
            .chain([n.as_str()])
            .collect();
        Notification {
            title: "Your review is requested".into(),
            body: format!("{} #{n}: {}", change.repo, change.title),
            tag: tag(&change.repo, change.n),
            link: ducklink::mint(&self.session.chain_id, forge_contract::PROGRAM, &segments)
                .unwrap_or_default(),
            attention: true,
            ..Notification::default()
        }
    }
}

fn tag(repo: &str, n: u64) -> String {
    format!("{repo}#{n}")
}

#[cfg(test)]
mod tests;
