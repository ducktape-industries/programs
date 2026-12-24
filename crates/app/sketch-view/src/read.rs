//! Open at a bounded set of object numbers, a page drawn as it lands, and cross the gap with the same
//! stream used live. Each read holds how it ended, so asking again asks for what was refused.
use sketch_contract::{Change, Find, Head, Packet, PageRequest, Reason, Snapshot, ask};
use std::collections::BTreeSet;
use view::Paged;
use view::prelude::*;

const PAGE: u64 = 100;

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(PAGE),
    }
}

/// The read of a board: at most one is on its way, `again` where the board moved under it.
#[derive(Default)]
pub enum BoardRead {
    #[default]
    Rests,
    Reading {
        again: bool,
        _read: Task<()>,
    },
    Missing,
    Failed(String),
}
impl BoardRead {
    pub fn failed(&self) -> Option<&str> {
        match self {
            BoardRead::Failed(why) => Some(why),
            _ => None,
        }
    }
    pub fn is_missing(&self) -> bool {
        matches!(self, BoardRead::Missing)
    }
    /// The board's head was refused; a read on its way says for itself how it ends.
    pub fn refused(&mut self, refusal: Error) {
        let is_reading = matches!(self, BoardRead::Reading { .. });
        if !is_reading {
            *self = BoardRead::Failed(refusal.message);
        }
    }
}

/// The read of one change that ends the draft it carries.
pub enum Settling {
    Reading { _read: Task<()> },
    Failed(String),
}
impl Settling {
    pub fn failed(&self) -> Option<&str> {
        match self {
            Settling::Reading { .. } => None,
            Settling::Failed(why) => Some(why),
        }
    }
}

/// The board's changes up to the one it was at when they were asked for, newest first.
pub struct History {
    pub through: u64,
    pub changes: Paged<Change, Sketches>,
}

pub struct Refresh {
    pub head: Head,
    pub opened: bool,
    pub packets: Vec<Packet>,
}

pub async fn refresh(
    host: Host,
    board: u64,
    account: u64,
    since: Option<u64>,
    mut drawn: impl FnMut(Vec<Snapshot>),
) -> Result<Option<Refresh>, Error> {
    let header = || host.query(ask::Board { board, account });
    let Some(first) = header().await? else {
        return Ok(None);
    };
    let opened = since.is_none();
    let (since, head) = match since {
        Some(number) => (number, first),
        None => {
            let through = first.board.last;
            let mut after = None;
            loop {
                let objects = host
                    .query(ask::Objects {
                        board,
                        find: Find::Drawing { through },
                        guards: Vec::new(),
                        ink: true,
                        page: page(after),
                    })
                    .await?;
                drawn(objects.items);
                match objects.next {
                    Some(next) => after = Some(next),
                    None => break,
                }
            }
            let Some(head) = header().await? else {
                return Ok(None);
            };
            (first.board.change, head)
        }
    };
    let through = head.board.change;
    let packets = if since >= through {
        Vec::new()
    } else {
        host.query_all(|after| ask::Changes {
            board,
            since,
            through,
            newest: false,
            details: true,
            page: page(after),
        })
        .await?
    };
    Ok(Some(Refresh {
        head,
        opened,
        packets,
    }))
}

/// One change, whole.
pub async fn change(host: Host, board: u64, number: u64) -> Result<Vec<Packet>, Error> {
    host.query_all(|after| ask::Changes {
        board,
        since: number - 1,
        through: number,
        newest: false,
        details: true,
        page: PageRequest { after, limit: None },
    })
    .await
}

/// The newest change of `account` still standing that is not in `but`.
pub async fn standing(
    host: Host,
    board: u64,
    account: u64,
    through: u64,
    but: BTreeSet<u64>,
) -> Result<Option<u64>, Error> {
    let mut seen = BTreeSet::new();
    let mut after = None;
    loop {
        let page = host
            .query(ask::Changes {
                board,
                since: 0,
                through,
                newest: true,
                details: false,
                page: PageRequest { after, limit: None },
            })
            .await?;
        for change in page.items.into_iter().map(|p| p.change) {
            if change.by != account {
                continue;
            }
            let (number, stands) = match change.reason {
                Reason::Edit => (change.number, true),
                Reason::Redo(n) => (n, true),
                Reason::Undo(n) => (n, false),
            };
            let newest_word = seen.insert(number);
            let found = newest_word && stands && !but.contains(&number);
            if found {
                return Ok(Some(number));
            }
        }
        if page.next.is_none() {
            return Ok(None);
        }
        after = page.next;
    }
}

use crate::{
    Panel, Sketches,
    scene::{between, enclose},
};
impl Sketches {
    pub fn history(&mut self, cx: &mut Context<Self>) {
        let Some(board) = self.session.route.board else {
            return;
        };
        let through = self.editor.number();
        let changes = move |reading: &Reading, after| {
            let page = reading.host().query(ask::Changes {
                board,
                since: 0,
                through,
                newest: true,
                details: false,
                page: PageRequest { after, limit: None },
            });
            async move {
                let page = page.await?;
                let changes = page.items.into_iter().map(|packet| packet.change);
                Ok((changes.collect(), page.next))
            }
        };
        let changes = Paged::new(
            changes,
            |v: &mut Sketches| Some(&mut v.editor.panel.history()?.changes),
            cx,
        );
        self.editor.panel = Panel::History(Box::new(History { through, changes }));
        cx.notify();
    }
    pub fn locate(&mut self, n: u64, cx: &mut Context<Self>) {
        let Some(board) = self.session.route.board else {
            return;
        };
        if !(1..=self.editor.number()).contains(&n) {
            self.editor.notice = Some("No such change".into());
            cx.notify();
            return;
        }
        let work = change(cx.host(), board, n);
        self.editor.jump = Some(cx.land(work, move |v, result, cx| {
            let e = &mut v.editor;
            e.jump = None;
            match result {
                Ok(packets) => {
                    let scene = &e.paper.scene;
                    let author = packets.first().map(|p| p.change.by).unwrap_or_default();
                    let mut deleted = Vec::new();
                    let mut areas = Vec::new();
                    e.selected.clear();
                    for row in packets.into_iter().flat_map(|p| p.objects) {
                        let o = row.object;
                        if let Some(a) = scene.area(o.id).filter(|_| o.alive()) {
                            e.selected.insert(o.id);
                            areas.push(a);
                        } else {
                            deleted.push(format!("#{} {}", o.id, o.text()));
                            if let Some(a) = o
                                .area()
                                .or_else(|| scene.line(&o).map(|(a, b)| between(a, b)))
                            {
                                areas.push(a);
                            }
                        }
                    }
                    let suffix = if deleted.is_empty() {
                        String::new()
                    } else {
                        format!(" · Deleted: {}", deleted.join(", "))
                    };
                    e.notice = Some(format!("Change {n} · account {author}{suffix}"));
                    if e.panel.typing().is_none() {
                        e.panel = Panel::None;
                    }
                    e.fit_to(areas.into_iter().reduce(enclose));
                }
                Err(err) => e.notice = Some(err.message),
            }
            cx.notify();
        }));
        cx.notify();
    }
}
