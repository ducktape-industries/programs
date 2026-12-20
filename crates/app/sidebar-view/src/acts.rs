//! Desk's acts: each row offers a star or an unstar and its removal (`host.acts`), named by what it
//! does and the row's key, so a run acts on that row whatever Desk shows by then.
use view::acts::{Act, Running};
use view::prelude::*;

use crate::Sidebar;

const STAR: &str = "star";
const UNSTAR: &str = "unstar";
const REMOVE: &str = "remove";
const GONE: &str = "That row is no longer on Desk.";
const UNREAD: &str = "Desk is still being read.";

fn act(does: &str, key: &str, target: &str, name: &str) -> Act {
    Act {
        id: format!("{does}/{key}"),
        target: target.to_owned(),
        name: name.to_owned(),
        place: "Desk".to_owned(),
        inputs: Vec::new(),
    }
}

impl Sidebar {
    pub(crate) fn desk_ready(&self) -> bool {
        let rows_read = self.shared.loaded();
        rows_read & self.loaded
    }

    pub(crate) fn offer_acts(&mut self, cx: &mut Context<Self>) {
        let mut acts = Vec::new();
        if self.desk_ready() {
            for (key, row) in self.rows.shown() {
                let title = row.shown_title();
                let star = match row.favourite {
                    true => act(UNSTAR, key, &title, "Unstar"),
                    false => act(STAR, key, &title, "Star"),
                };
                acts.extend([star, act(REMOVE, key, &title, "Remove")]);
            }
        }
        self.acts.offer(acts, &cx.host());
    }

    pub(crate) fn ran(
        &mut self,
        id: String,
        _: Vec<String>,
        running: Running,
        cx: &mut Context<Self>,
    ) {
        let Some((does, key)) = id.split_once('/') else {
            return running.refused(GONE.to_owned());
        };
        let Some(row) = self.rows.open.get(key).cloned() else {
            return running.refused(GONE.to_owned());
        };
        let title = row.shown_title();
        match does {
            STAR | UNSTAR => {
                let starred = does == STAR;
                let holds = match row.favourite == starred {
                    true => self.desk_ready(),
                    false => self.star(&row.program, &row.item, &row.title, cx),
                };
                match (holds, starred) {
                    (false, _) => running.refused(UNREAD.to_owned()),
                    (true, true) => running.done(format!("Starred {title}")),
                    (true, false) => running.done(format!("Unstarred {title}")),
                }
            }
            REMOVE => match self.remove(key, cx) {
                true => running.done(format!("Removed {title} from Desk")),
                false => running.refused(UNREAD.to_owned()),
            },
            _ => running.refused(GONE.to_owned()),
        }
        cx.notify();
    }
}
