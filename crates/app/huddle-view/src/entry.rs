//! Capture-free discovery and explicit device-check intentions.
use crate::{Huddle, Screen};
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Entry {
    pub(crate) rooms: Vec<huddle_contract::PublicRoom>,
    pub(crate) active: Vec<huddle_contract::Listed>,
    pub(crate) next: Option<Vec<u8>>,
    pub(crate) status: DirectoryStatus,
    pub(crate) generation: u64,
    pub(crate) active_generation: u64,
    pub(crate) intent: Option<Intent>,
}

#[derive(Default)]
pub(crate) enum DirectoryStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

pub(crate) enum Intent {
    Private,
    NewPublic,
    Join(String),
    Place(huddle_contract::Place),
}

impl Huddle {
    pub(crate) fn prepare_entry(&mut self, intent: Intent, cx: &mut Context<Self>) {
        let cannot_join = self.session.account.is_none() && !matches!(intent, Intent::Private);
        if cannot_join {
            return;
        }
        self.hang_up(cx);
        self.leave_door(cx);
        self.entry.intent = Some(intent);
        self.screen = Screen::Check;
        self.list(cx);
        cx.notify();
    }

    pub(crate) fn complete_entry(&mut self, cx: &mut Context<Self>) {
        match self.entry.intent.take() {
            Some(Intent::NewPublic) => self.start_public(cx),
            Some(Intent::Join(id)) => {
                self.enter_call(id, None, cx);
                self.join_row(cx);
            }
            Some(Intent::Place(place)) => self.start_at(place, Vec::new(), cx),
            Some(Intent::Private) | None => {}
        }
    }
    pub(crate) fn read_public(&mut self, reset: bool, cx: &mut Context<Self>) {
        if reset {
            self.entry.generation += 1;
            self.entry.next = None;
            self.entry.status = DirectoryStatus::Idle;
        } else {
            let unavailable =
                self.entry.next.is_none() || matches!(self.entry.status, DirectoryStatus::Loading);
            if unavailable {
                return;
            }
        }
        if !self.session.connected {
            return;
        }
        let generation = self.entry.generation;
        let query = huddle_contract::ask::PublicRooms {
            page: store::PageRequest {
                after: self.entry.next.clone(),
                limit: None,
            },
        };
        self.entry.status = DirectoryStatus::Loading;
        let response = cx.host().query(query);
        cx.land(response, move |view, result, cx| {
            if view.entry.generation != generation {
                return;
            }
            match result {
                Ok(page) => {
                    if reset {
                        view.entry.rooms.clear();
                    }
                    view.entry.rooms.extend(page.items);
                    view.entry.next = page.next;
                    view.entry.status = DirectoryStatus::Ready;
                }
                Err(error) => view.entry.status = DirectoryStatus::Failed(error.message),
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn read_active(&mut self, cx: &mut Context<Self>) {
        self.entry.active_generation += 1;
        let generation = self.entry.active_generation;
        if !self.session.connected {
            return;
        }
        let Some(account) = self.session.account else {
            return;
        };
        let response = cx.host().query(huddle_contract::ask::Mine { account });
        cx.land(response, move |view, result, cx| {
            if view.entry.active_generation != generation {
                return;
            }
            let calls = match result {
                Ok(calls) => calls,
                Err(refusal) => return cx.log_refused("the calls you joined", &refusal),
            };
            view.entry.active = calls
                .into_iter()
                .filter(|listed| listed.call.joined.contains(&account))
                .collect();
            cx.notify();
        })
        .detach();
    }
}
