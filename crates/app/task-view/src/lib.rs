//! Tasks: every task by status, and one task opened by its number (its head, NOW, links and
//! steps newest first), each list read a page at a time and again whenever task writes; its
//! notifier lists the reader's open tasks in one folded Tasks group of the sidebar.
#![cfg_attr(feature = "notifier", allow(dead_code))]
mod notifier;
#[cfg(not(feature = "notifier"))]
mod read;
#[cfg(all(test, not(feature = "notifier")))]
mod tests;
#[cfg(not(feature = "notifier"))]
mod ui;
mod words;

pub use notifier::TaskNotices;
#[cfg(feature = "notifier")]
view::export_notifier!(TaskNotices);

#[cfg(not(feature = "notifier"))]
pub use shown::*;

#[cfg(not(feature = "notifier"))]
mod shown {
    use std::collections::HashMap;

    use serde::{Deserialize, Serialize};
    use view::Paged;
    use view::methods::{HostRoute, HostShowing, HostTitle};
    use view::prelude::*;

    use crate::read::{FINISHED, OPEN, links_page, read_head, shelf_page, steps_page};
    use crate::words::{route_of, task_title};

    pub const PAGE: u64 = 20;

    #[derive(Default, Serialize, Deserialize)]
    pub struct Tasks {
        pub(crate) finished: bool,
        pub(crate) opened: Option<u32>,
        pub(crate) task: Reread<Option<Head>>,
        #[serde(skip)]
        pub(crate) shelves: Vec<(Word, Listed<Line>)>,
        #[serde(skip)]
        pub(crate) links: Option<Listed<String>>,
        #[serde(skip)]
        pub(crate) steps: Option<Listed<Said>>,
        #[serde(skip)]
        pub(crate) names: HashMap<u64, Option<String>>,
        #[serde(skip)]
        naming: HashMap<u64, view::Task<()>>,
        #[serde(skip)]
        title: Option<String>,
        #[serde(skip)]
        showing: Option<String>,
    }

    /// One task as a list shows it.
    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Line {
        pub id: u32,
        pub title: String,
        pub now: String,
    }

    /// A status as the view names and tints it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Word {
        Active,
        Waiting,
        #[default]
        Todo,
        Done,
        Cancelled,
    }

    /// One task opened: its row as its head shows it.
    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Head {
        pub id: u32,
        pub title: String,
        pub status: Word,
        pub owner: Option<u64>,
        pub requester: Option<u64>,
        pub now: String,
        pub steps: u32,
        pub opened: Said,
    }

    /// One step or stamp: what it says, who wrote it, at which block, and whether it set the NOW.
    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    pub struct Said {
        pub what: String,
        pub by: u64,
        pub height: u64,
        pub sets_now: bool,
    }

    /// A listing of task read a page at a time, the view drawn again as its pages land.
    pub(crate) struct Listed<T> {
        pages: Entity<Paged<T>>,
        _landed: Subscription,
    }

    /// What a list shows of a listing: the rows read, whether more follow, and how its read went.
    pub(crate) struct Held<T> {
        pub(crate) rows: Vec<T>,
        pub(crate) more: bool,
        pub(crate) loading: bool,
        pub(crate) failed: Option<Error>,
    }

    impl<T: Clone + PartialEq + 'static> Listed<T> {
        fn new<F>(
            ask: impl Fn(Option<Vec<u8>>) -> F + 'static,
            cx: &mut Context<Tasks>,
        ) -> Listed<T>
        where
            F: Future<Output = Result<(Vec<T>, Option<Vec<u8>>), Error>> + 'static,
        {
            let pages = cx.new(|cx| Paged::new(ask, cx));
            let landed = cx.observe(&pages, |_, _, cx| cx.notify());
            Listed {
                pages,
                _landed: landed,
            }
        }

        pub(crate) fn held(&self) -> Held<T> {
            self.pages.read(|pages| Held {
                rows: pages.rows().to_vec(),
                more: pages.count() > pages.rows().len(),
                loading: pages.is_loading(),
                failed: pages.failed().cloned(),
            })
        }

        fn more(&self, cx: &mut Context<Tasks>) {
            let held = self.pages.read(|pages| pages.rows().len());
            self.pages
                .update(cx, |pages, cx| pages.show(held..held + 1, cx));
        }

        fn reread(&self, cx: &mut Context<Tasks>) {
            self.pages.update(cx, |pages, cx| pages.reread(cx));
        }
    }

    impl View for Tasks {
        const NAME: &'static str = "Tasks";
        const DESCRIPTION: &'static str =
            "Each piece of work: its NOW, its steps and the resources it links, by status.";
        const ICON: &'static str = "icons/list-checks.svg";
        const TINT: Tint = Tint::Green;
        const GROUP: &'static str = "Work";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];
        const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            cx.follow::<HostRoute>((), |view, route, cx| match route {
                Ok(route) => view.open(route_of(&route), cx),
                Err(refusal) => cx.log_refused("the route", &refusal),
            })
            .detach();
            cx.follow::<Changes<::task::Task>>((), |view, change, cx| match change {
                Ok(_) => view.reread(cx),
                Err(refusal) => cx.log_refused("task's changes", &refusal),
            })
            .detach();
            self.shelve(cx);
            self.list_opened(cx);
            self.reread_task(cx);
        }
    }

    export_view!(Tasks);

    impl Tasks {
        pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
            for (_, shelf) in &self.shelves {
                shelf.reread(cx);
            }
            if let Some(links) = &self.links {
                links.reread(cx);
            }
            if let Some(steps) = &self.steps {
                steps.reread(cx);
            }
            self.reread_task(cx);
        }

        pub(crate) fn reread_task(&mut self, cx: &mut Context<Self>) {
            cx.reread(
                self,
                |view| &mut view.task,
                |view, cx| read_head(cx.host(), view.opened),
                Self::reread_task,
            );
        }

        fn shelve(&mut self, cx: &mut Context<Self>) {
            let words = match self.finished {
                true => [OPEN.as_slice(), FINISHED.as_slice()].concat(),
                false => OPEN.to_vec(),
            };
            self.shelves.retain(|(word, _)| words.contains(word));
            for word in words {
                if self.shelves.iter().any(|(held, _)| *held == word) {
                    continue;
                }
                let host = cx.host();
                let shelf = Listed::new(move |after| shelf_page(host.clone(), word, after), cx);
                self.shelves.push((word, shelf));
            }
        }

        fn list_opened(&mut self, cx: &mut Context<Self>) {
            let Some(task) = self.opened else {
                self.links = None;
                self.steps = None;
                return;
            };
            let host = cx.host();
            self.links = Some(Listed::new(
                move |after| links_page(host.clone(), task, after),
                cx,
            ));
            let host = cx.host();
            self.steps = Some(Listed::new(
                move |after| steps_page(host.clone(), task, after),
                cx,
            ));
        }

        pub(crate) fn open(&mut self, task: Option<u32>, cx: &mut Context<Self>) {
            if self.opened != task {
                self.opened = task;
                *self.task = Loadable::Idle;
                self.reread_task(cx);
                self.list_opened(cx);
            }
            self.settle(cx);
            cx.notify();
        }

        pub(crate) fn show_finished(&mut self, cx: &mut Context<Self>) {
            self.finished = !self.finished;
            self.shelve(cx);
            cx.notify();
        }

        pub(crate) fn more_of(&mut self, word: Word, cx: &mut Context<Self>) {
            if let Some((_, shelf)) = self.shelves.iter().find(|(held, _)| *held == word) {
                shelf.more(cx);
            }
        }

        pub(crate) fn more_links(&mut self, cx: &mut Context<Self>) {
            if let Some(links) = &self.links {
                links.more(cx);
            }
        }

        pub(crate) fn more_steps(&mut self, cx: &mut Context<Self>) {
            if let Some(steps) = &self.steps {
                steps.more(cx);
            }
        }

        pub(crate) fn opened_task(&self) -> Option<&Head> {
            match &*self.task {
                Loadable::Ready(Some(task)) | Loadable::Reloading(Some(task), _) => Some(task),
                _ => None,
            }
        }

        pub(crate) fn settle(&mut self, cx: &mut Context<Self>) {
            let title = match (self.opened, self.opened_task()) {
                (Some(_), Some(task)) => task_title(task.id, &task.title),
                (Some(id), None) => format!("T-{id}"),
                (None, _) => "Tasks".to_owned(),
            };
            if self.title.as_deref() != Some(title.as_str()) {
                cx.host().notify::<HostTitle>(title.clone());
                self.title = Some(title);
            }
            let showing = self.opened.map(|id| id.to_string()).unwrap_or_default();
            if self.showing.as_ref() != Some(&showing) {
                cx.host().notify::<HostShowing>(showing.clone());
                self.showing = Some(showing);
            }
        }

        pub(crate) fn who(&mut self, account: Option<u64>, cx: &mut Context<Self>) -> String {
            let Some(account) = account else {
                return "no one".to_owned();
            };
            match self.names.get(&account) {
                Some(Some(name)) => return name.clone(),
                Some(None) => return format!("account {account}"),
                None => {}
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = self.naming.entry(account) {
                let host = cx.host();
                slot.insert(cx.spawn(async move |this, cx| {
                    let read = host.query(identity::ask::Profile { number: account }).await;
                    let _ = this.update(cx, |view, cx| {
                        view.naming.remove(&account);
                        let name = read.ok().flatten().map(|profile| profile.name);
                        view.names.insert(account, name);
                        cx.notify();
                    });
                }));
            }
            format!("account {account}")
        }
    }
}
