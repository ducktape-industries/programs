//! The sidebar's rows as one state machine: what the store holds, what each of the host's updates
//! adds to it, and the order the rows show in. The view hands it the host's state and writes what
//! it answers.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use view::methods::{SlotNotice, SlotNotices, SlotWindows};

pub(crate) const OPEN: &str = "open/";
pub(crate) const PUSHED: &str = "pushed/";

/// One row the user has: an item they opened, or one a notice pushed to them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub(crate) struct OpenItem {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
    pub(crate) opened: u64,
    pub(crate) favourite: bool,
    pub(crate) pushed: bool,
}

impl OpenItem {
    pub(crate) fn shown_title(&self) -> String {
        match self.title.is_empty() {
            true => self.item.clone(),
            false => self.title.clone(),
        }
    }
}

pub(crate) fn open_key(program: &str, item: &str) -> String {
    format!("{OPEN}{}.{}", hex(program), hex(item))
}

pub(crate) fn pushed_key(program: &str, item: &str) -> String {
    format!("{PUSHED}{}.{}", hex(program), hex(item))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// The rows and the newest post handled for each pushed item, as the store holds them.
#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Rows {
    pub(crate) open: BTreeMap<String, OpenItem>,
    pub(crate) handled: BTreeMap<String, u64>,
}

/// What one update asks the store to keep and to drop.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Writes {
    pub(crate) open: Vec<(String, OpenItem)>,
    pub(crate) handled: Vec<(String, u64)>,
    pub(crate) dropped: Vec<String>,
}

impl Writes {
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty() & self.handled.is_empty() & self.dropped.is_empty()
    }
}

impl Rows {
    fn next_opened(&self) -> u64 {
        self.open
            .values()
            .map(|item| item.opened + 1)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn windows_moved(&self, windows: &SlotWindows) -> Writes {
        let mut writes = Writes::default();
        let mut opened = self.next_opened();
        let panes_here = windows
            .windows
            .iter()
            .filter(|window| window.window == windows.here)
            .flat_map(|window| &window.panes);
        for pane in panes_here {
            if pane.item.is_empty() {
                continue;
            }
            let key = open_key(&pane.program, &pane.item);
            let written = writes.open.iter().any(|(written, _)| *written == key);
            match self.open.get(&key) {
                _ if written => {}
                Some(item) => {
                    let title = match pane.title.is_empty() {
                        true => item.title.clone(),
                        false => pane.title.clone(),
                    };
                    let seen = OpenItem {
                        pushed: false,
                        title,
                        ..item.clone()
                    };
                    if seen != *item {
                        writes.open.push((key, seen));
                    }
                }
                None => {
                    let item = OpenItem {
                        program: pane.program.clone(),
                        item: pane.item.clone(),
                        title: pane.title.clone(),
                        opened,
                        favourite: false,
                        pushed: false,
                    };
                    writes.open.push((key, item));
                    opened += 1;
                }
            }
        }
        writes
    }

    pub(crate) fn notices_moved(&self, windows: &SlotWindows, notices: &SlotNotices) -> Writes {
        let mut writes = Writes::default();
        let here_is_in_front = windows.front == Some(windows.here);
        if !here_is_in_front {
            return writes;
        }
        let mut newest: BTreeMap<String, &SlotNotice> = BTreeMap::new();
        for row in notices.rows.iter().filter(|row| !row.item.is_empty()) {
            let key = pushed_key(&row.program, &row.item);
            let newer = newest.get(&key).is_none_or(|kept| row.posted > kept.posted);
            if newer {
                newest.insert(key, row);
            }
        }
        let mut opened = self.next_opened();
        for (key, row) in &newest {
            let is_a_new_push = (self.handled.get(key)).is_none_or(|handled| row.posted > *handled);
            if !is_a_new_push {
                continue;
            }
            writes.handled.push((key.clone(), row.posted));
            let open = open_key(&row.program, &row.item);
            if self.open.contains_key(&open) {
                continue;
            }
            let pushed = OpenItem {
                program: row.program.clone(),
                item: row.item.clone(),
                title: row.title.clone(),
                opened,
                favourite: false,
                pushed: true,
            };
            writes.open.push((open, pushed));
            opened += 1;
        }
        writes.dropped = self
            .handled
            .keys()
            .filter(|key| !newest.contains_key(*key))
            .cloned()
            .collect();
        writes
    }

    pub(crate) fn starred(&self, key: &str) -> Writes {
        let Some(item) = self.open.get(key) else {
            return Writes::default();
        };
        let flipped = OpenItem {
            favourite: !item.favourite,
            ..item.clone()
        };
        Writes {
            open: vec![(key.to_owned(), flipped)],
            ..Writes::default()
        }
    }

    pub(crate) fn removed(&self, key: &str) -> Writes {
        Writes {
            dropped: vec![key.to_owned()],
            ..Writes::default()
        }
    }

    pub(crate) fn apply(&mut self, writes: &Writes) {
        for (key, item) in &writes.open {
            self.open.insert(key.clone(), item.clone());
        }
        for (key, posted) in &writes.handled {
            self.handled.insert(key.clone(), *posted);
        }
        for key in &writes.dropped {
            self.open.remove(key);
            self.handled.remove(key);
        }
    }

    pub(crate) fn kept(&mut self, key: &str, open: Option<OpenItem>, handled: Option<u64>) {
        match open {
            Some(item) => self.open.insert(key.to_owned(), item),
            None => self.open.remove(key),
        };
        match handled {
            Some(posted) => self.handled.insert(key.to_owned(), posted),
            None => self.handled.remove(key),
        };
    }

    pub(crate) fn shown(&self) -> Vec<(&String, &OpenItem)> {
        let mut shown: Vec<_> = self.open.iter().collect();
        shown.sort_by(|(left_key, left), (right_key, right)| {
            right
                .favourite
                .cmp(&left.favourite)
                .then(left.opened.cmp(&right.opened))
                .then(left_key.cmp(right_key))
        });
        shown
    }
}

pub(crate) fn front(windows: &SlotWindows) -> Option<String> {
    let front = windows.front?;
    let window = windows
        .windows
        .iter()
        .find(|window| window.window == front)?;
    let pane = window.panes.get(window.front_pane as usize)?;
    Some(open_key(&pane.program, &pane.item))
}
