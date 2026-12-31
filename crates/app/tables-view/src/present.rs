//! Who else is writing in a cell of the open table now: each person's view says its own cell over the
//! table's live tracks, never on chain, and hears the others'. Whoever only looks is told to nobody, and
//! what an agent writes shows as it lands (`fresh.rs`), since it opens no table.
use std::collections::BTreeMap;

use tables_contract::presence::{self, Here, Said};
use tables_contract::{Contract, Op};
use view::live::{DEFAULT_PRIORITY, Received, Track};
use view::methods::LiveStart;
use view::prelude::*;

use crate::Tables;
use crate::at::Takes;
use crate::held::Open;

struct Saying {
    track: Track<Said>,
    here: Here,
}

impl Saying {
    fn says(&mut self, here: Here, host: &Host) {
        self.here = here;
        self.track.next_group(host);
        self.track.send(host, &Said::of(&here));
    }
}

struct Other {
    here: Option<Here>,
    _hearing: Task<()>,
}

#[derive(Default)]
pub(crate) struct Present {
    /// The table whose people are heard.
    heard: Option<(u64, Task<()>)>,
    said: Option<Saying>,
    /// What the next track goes by: no two may go by one.
    name: Option<String>,
    naming: Option<Task<()>>,
    /// By the account and the track it says its cell on.
    others: BTreeMap<(u64, String), Other>,
}

impl Open {
    fn writers(&self, is_there: impl Fn(Here) -> bool) -> Vec<u64> {
        let others = self.present.others.iter();
        let there = others.filter(|(_, other)| other.here.is_some_and(&is_there));
        let mut writers: Vec<u64> = there.map(|((by, _), _)| *by).collect();
        writers.dedup();
        writers
    }

    /// Who else is writing in a cell.
    pub(crate) fn writing_in(&self, row: u64, column: u32) -> Vec<u64> {
        self.writers(|here| here == Here { row, column })
    }

    /// Who else is writing in any cell of a row.
    pub(crate) fn writing_in_row(&self, row: u64) -> Vec<u64> {
        self.writers(|here| here.row == row)
    }

    /// The cell that is open here to be written, once its row has a number that others know it by.
    fn my_cell(&self) -> Option<Here> {
        let at = self.at.as_ref().filter(|at| at.takes != Takes::Nothing)?;
        self.rows.contains_key(&at.row).then_some(Here {
            row: at.row,
            column: at.column,
        })
    }
}

impl Tables {
    pub(crate) fn seen_on_screen(&mut self, is_on_screen: bool, cx: &mut Context<Self>) {
        self.is_on_screen = is_on_screen;
        cx.notify();
    }

    pub(crate) fn settles_who_writes(&mut self, cx: &mut Context<Self>) {
        let is_read_here = self.is_on_screen & self.card.is_a_page() & self.account.is_some();
        let stands = |table: &&tables_contract::Table| table.removed.is_none();
        let table = self.open.table().filter(stands).map(|table| table.table);
        let table = table.filter(|_| is_read_here);
        self.hears_who_writes(table, cx);
        self.says_my_cell(table.zip(self.open.my_cell()), cx);
    }

    fn says_my_cell(&mut self, mine: Option<(u64, Here)>, cx: &mut Context<Self>) {
        let (Some((table, here)), Some(account)) = (mine, self.account) else {
            self.open.present.said = None;
            return;
        };
        let host = cx.host();
        if let Some(said) = &mut self.open.present.said {
            if said.here != here {
                said.says(here, &host);
            }
            return;
        }
        let Some(name) = self.open.present.name.take() else {
            return self.names_my_track(cx);
        };
        let request = LivePublish {
            track: LiveTrack {
                room: presence::room(table),
                name: presence::track(account, &name),
            },
            mode: LiveMode::Stream,
            priority: DEFAULT_PRIORITY,
        };
        let track = Track::publish(cx, request, |view: &mut Self, item, cx| {
            view.heard_of_mine(item, cx)
        });
        let mut saying = Saying { track, here };
        saying.says(here, &host);
        self.open.present.said = Some(saying);
    }

    fn names_my_track(&mut self, cx: &mut Context<Self>) {
        if self.open.present.naming.is_some() {
            return;
        }
        let random = cx.host().ask::<HostRandom>(32);
        self.open.present.naming = Some(cx.land(random, |view, random, cx| {
            view.open.present.naming = None;
            match random {
                Ok(bytes) => {
                    view.open.present.name = Some(abi::hex(&bytes));
                    view.settles_who_writes(cx);
                }
                Err(refused) => cx.log_refused("a name for my live track", &refused),
            }
        }));
    }

    fn heard_of_mine(&mut self, item: Result<Publishing, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(Publishing::Waiting) => {}
            Ok(Publishing::Subscribers(_) | Publishing::Cut { .. }) => {
                let host = cx.host();
                if let Some(said) = &mut self.open.present.said {
                    said.says(said.here, &host);
                }
            }
            Err(refused) => {
                cx.log_refused("the cell I am writing in", &refused);
                self.open.present.said = None;
            }
        }
    }

    fn hears_who_writes(&mut self, table: Option<u64>, cx: &mut Context<Self>) {
        let present = &mut self.open.present;
        if present.heard.as_ref().map(|(table, _)| *table) == table {
            return;
        }
        present.heard = None;
        present.others.clear();
        let Some(table) = table else { return };
        let hearing = cx.follow::<LiveTracks>(presence::room(table), move |view, item, cx| {
            match item {
                Ok(Watching::Waiting) => {
                    view.open.present.others.clear();
                    view.opens_the_room(table, cx);
                }
                Ok(Watching::Announce(track)) => view.hears_of_a_track(table, track, cx),
                Err(refused) => {
                    view.open.present.others.clear();
                    cx.log_refused("who is writing in the table", &refused);
                }
            }
            cx.notify();
        });
        self.open.present.heard = Some((table, hearing));
    }

    fn opens_the_room(&mut self, table: u64, cx: &mut Context<Self>) {
        let op = Op::PrepareLive { table };
        let sent = cx.host().unfelt().ask::<Submit<Contract>>(op);
        cx.land(sent, |_, answer, cx| {
            if let Some(said) = view::design::failure(&answer) {
                cx.host().log(format!("the table's live room: {said}"));
            }
        })
        .detach();
    }

    fn hears_of_a_track(&mut self, table: u64, track: LiveAnnounce, cx: &mut Context<Self>) {
        if Some(track.by) == self.account {
            return;
        }
        let whose = (track.by, track.name.clone());
        self.open.present.others.remove(&whose);
        if !track.up {
            return;
        }
        let request = LiveSubscribe {
            track: LiveTrack {
                room: presence::room(table),
                name: track.name,
            },
            from: LiveStart::Latest,
        };
        let of = whose.clone();
        let hearing = view::live::subscribe(cx, request, move |view: &mut Self, item, cx| {
            view.hears_of_a_cell(&of, item, cx)
        });
        let other = Other {
            here: None,
            _hearing: hearing,
        };
        self.open.present.others.insert(whose, other);
    }

    fn hears_of_a_cell(
        &mut self,
        whose: &(u64, String),
        item: Result<Received<Said>, Error>,
        cx: &mut Context<Self>,
    ) {
        let here = match item {
            Ok(Received::Object { value, .. }) => value.read(),
            Ok(Received::Waiting | Received::Opened { .. } | Received::GroupEnd { .. }) => return,
            Err(refused) => {
                cx.log_refused("the cell somebody is writing in", &refused);
                None
            }
        };
        let Some(other) = self.open.present.others.get_mut(whose) else {
            return;
        };
        if other.here != here {
            other.here = here;
            cx.notify();
        }
    }
}
