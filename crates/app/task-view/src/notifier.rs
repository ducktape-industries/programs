//! Task's notifier: the session account's open tasks (those it owns or asked for) as the top level
//! of task's list, which the sidebar folds under its Tasks row, and the title of each task a pane
//! or row asks for, each again as task writes.
use std::collections::{BTreeMap, BTreeSet};

use view::Notifier;
use view::methods::{
    AnswerFolderList, AnswerTitles, FolderAsks, FolderRow, ListRow, TitleAsked, TitleAsks,
    WatchFolderAsks, WatchTitleAsks, refusal,
};
use view::prelude::*;

use crate::words::{route_of, task_title};
use ::task::{PageRequest, TaskRow};

/// The session account's open tasks and the titles asked, with the open asks they answer.
#[derive(Default)]
pub struct TaskNotices {
    account: Option<u64>,
    era: u64,
    mine: Option<Result<Vec<(u32, String)>, String>>,
    asked: BTreeMap<u64, Vec<u32>>,
    titles: BTreeMap<u32, Option<String>>,
    folder_asks: FolderAsks,
    title_asks: TitleAsks,
}

fn log_refused<T>(cx: &mut Context<T>, what: &str, refusal: &Error) {
    cx.host()
        .log(format!("{}: {what} refused: {refusal}", TaskNotices::NAME));
}

impl Notifier for TaskNotices {
    const NAME: &'static str = "Tasks";
    const CAPABILITIES: &'static [Capability] =
        &[Capability::Program, Capability::Host, Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.follow::<HostSession>((), |notices, session, cx| match session {
            Ok(session) => notices.session_changed(session.account, cx),
            Err(refusal) => log_refused(cx, "the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<::task::Task>>((), |notices, change, cx| match change {
            Ok(_) => notices.task_changed(cx),
            Err(refusal) => log_refused(cx, "task's changes", &refusal),
        })
        .detach();
        cx.follow::<WatchFolderAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => {
                notices.folder_asks.heard(asked);
                notices.answer_folders(cx);
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the folder list asks", &refused),
        })
        .detach();
        cx.follow::<WatchTitleAsks>((), |notices, asked, cx| match asked {
            Ok(asked) => notices.titles_asked(asked, cx),
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => log_refused(cx, "the title asks", &refused),
        })
        .detach();
        Self::default()
    }
}

impl TaskNotices {
    fn session_changed(&mut self, account: Option<u64>, cx: &mut Context<Self>) {
        if self.account == account {
            return;
        }
        self.account = account;
        self.era += 1;
        self.mine = None;
        self.load_mine(cx);
    }

    fn task_changed(&mut self, cx: &mut Context<Self>) {
        self.load_mine(cx);
        let asked = self.asked_tasks().into_iter().collect();
        self.load_titles(asked, cx);
    }

    fn asked_tasks(&self) -> BTreeSet<u32> {
        self.asked.values().flatten().copied().collect()
    }

    fn load_mine(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            self.mine = Some(Ok(Vec::new()));
            self.answer_folders(cx);
            return;
        };
        let era = self.era;
        let host = cx.host();
        let work = async move {
            host.query_all(|after| ::task::ask::Involved {
                account,
                page: PageRequest {
                    after,
                    ..PageRequest::every()
                },
            })
            .await
        };
        cx.land(
            work,
            move |notices, read: Result<Vec<TaskRow>, Error>, cx| {
                if notices.era != era {
                    return;
                }
                notices.mine = Some(match read {
                    Ok(rows) => Ok(open_of(rows)),
                    Err(refused) => Err(view::design::sentence(&refused)),
                });
                notices.answer_folders(cx);
                notices.answer_titles(cx);
            },
        )
        .detach();
    }

    fn titles_asked(&mut self, asked: TitleAsked, cx: &mut Context<Self>) {
        let unread = match &asked {
            TitleAsked::Open { ask, items } => {
                let tasks: Vec<u32> = items.iter().filter_map(|item| route_of(item)).collect();
                let unread = (tasks.iter())
                    .filter(|task| !self.titles.contains_key(task))
                    .copied()
                    .collect();
                self.asked.insert(*ask, tasks);
                unread
            }
            TitleAsked::Closed { ask } => {
                self.asked.remove(ask);
                let still_asked = self.asked_tasks();
                self.titles.retain(|task, _| still_asked.contains(task));
                Vec::new()
            }
        };
        self.title_asks.heard(asked);
        self.load_titles(unread, cx);
        self.answer_titles(cx);
    }

    fn load_titles(&mut self, tasks: Vec<u32>, cx: &mut Context<Self>) {
        for task in tasks {
            let host = cx.host();
            let work = async move { host.query(::task::ask::Task { task }).await };
            cx.land(
                work,
                move |notices, read: Result<Option<TaskRow>, Error>, cx| match read {
                    Ok(row) => {
                        let is_still_asked = notices.asked_tasks().contains(&task);
                        if is_still_asked {
                            let title = row.map(|row| task_title(row.id, &row.title));
                            notices.titles.insert(task, title);
                            notices.answer_titles(cx);
                        }
                    }
                    Err(refused) => log_refused(cx, "a task's title", &refused),
                },
            )
            .detach();
        }
    }

    fn answer_folders(&mut self, cx: &mut Context<Self>) {
        let Some(mine) = &self.mine else {
            return;
        };
        let answers = match mine {
            Ok(mine) => {
                let level = |folder: Option<&str>| levels(mine, folder);
                self.folder_asks.answers(Ok(&level))
            }
            Err(why) => self.folder_asks.answers(Err(why.as_str())),
        };
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerFolderList>(answer);
        }
    }

    fn answer_titles(&mut self, cx: &mut Context<Self>) {
        let mine: BTreeMap<u32, String> = match &self.mine {
            Some(Ok(mine)) => mine.iter().cloned().collect(),
            _ => BTreeMap::new(),
        };
        let titles = &self.titles;
        let title = |item: &str| {
            let task = route_of(item)?;
            (titles.get(&task).cloned().flatten()).or_else(|| mine.get(&task).cloned())
        };
        let answers = self.title_asks.answers(&title);
        let host = cx.host();
        for answer in answers {
            host.notify::<AnswerTitles>(answer);
        }
    }
}

fn open_of(rows: Vec<TaskRow>) -> Vec<(u32, String)> {
    (rows.into_iter())
        .map(|row| (row.id, task_title(row.id, &row.title)))
        .collect()
}

fn levels(mine: &[(u32, String)], folder: Option<&str>) -> Vec<FolderRow> {
    match folder {
        None => (mine.iter())
            .map(|(id, title)| {
                FolderRow::Item(ListRow {
                    item: id.to_string(),
                    title: title.clone(),
                })
            })
            .collect(),
        Some(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests;
