//! Open at a bounded set of object numbers, drawn each time as many again have landed, and cross the
//! gap with the same stream used live. Each read holds how it ended, so asking again asks for that.
use sketch_contract::{Address, Change, Find, Head, Packet, PageRequest, Snapshot, ask};
use view::Paged;
use view::prelude::*;

const PAGE: u64 = 100;
const PAGE_AT_MOST: u64 = 1_000;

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
            *self = BoardRead::Failed(design::sentence(&refusal));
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
    mut drawn: impl FnMut(Vec<Snapshot>, bool),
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
            let mut read = 0;
            let mut landed = Vec::new();
            loop {
                let limit = read.clamp(PAGE, PAGE_AT_MOST);
                let objects = host
                    .query(ask::Objects {
                        board,
                        find: Find::Drawing { through },
                        guards: Vec::new(),
                        ink: true,
                        page: PageRequest::resume(after, limit),
                    })
                    .await?;
                read += objects.items.len() as u64;
                landed.extend(objects.items);
                after = objects.next;
                let are_as_many_again = 2 * landed.len() as u64 >= read;
                let is_all = after.is_none();
                if are_as_many_again || is_all {
                    drawn(std::mem::take(&mut landed), is_all);
                }
                if is_all {
                    break;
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
        host.query_all_by(PAGE, |page| ask::Changes {
            board,
            since,
            through,
            newest: false,
            details: true,
            page,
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
    host.query_all_by(PAGE, |page| ask::Changes {
        board,
        since: number - 1,
        through: number,
        newest: false,
        details: true,
        page,
    })
    .await
}

use crate::{
    Panel, Sketches,
    said::Notice,
    scene::{Selection, between, enclose},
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
    /// Brings in sight what a link into the board shown names.
    pub fn shows(&mut self, named: Address, cx: &mut Context<Self>) {
        match named {
            Address::Board(_) => {}
            Address::Change { change, .. } => self.locate(change, cx),
            Address::Objects { objects, .. } => self.shows_objects(&objects, cx),
        }
    }
    fn shows_objects(&mut self, named: &Selection, cx: &mut Context<Self>) {
        let e = &mut self.editor;
        let scene = &e.paper.scene;
        let (standing, gone): (Selection, Selection) =
            (named.iter()).partition(|id| scene.objects.contains_key(id));
        let areas = standing.iter().filter_map(|id| scene.area(*id));
        let whole = areas.reduce(enclose);
        e.selected = standing;
        if !gone.is_empty() {
            let gone = say!(
                deleted_since_gone_of_these,
                gone = gone.len(),
                named = named.len()
            );
            e.notice = Some(Notice::Said(gone));
        }
        if e.panel.typing().is_none() {
            e.panel = Panel::None;
        }
        e.fit_to(whole);
        cx.notify();
    }
    pub fn locate(&mut self, n: u64, cx: &mut Context<Self>) {
        let Some(board) = self.session.route.board else {
            return;
        };
        if !(1..=self.editor.number()).contains(&n) {
            self.editor.notice = Some(Notice::Said(say!(no_such_change).into()));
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
                    let by = packets.first().map(|p| p.change.by).unwrap_or_default();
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
                    e.notice = Some(Notice::Change {
                        number: n,
                        by,
                        deleted,
                    });
                    if e.panel.typing().is_none() {
                        e.panel = Panel::None;
                    }
                    e.fit_to(areas.into_iter().reduce(enclose));
                }
                Err(err) => e.notice = Some(Notice::Said(design::sentence(&err))),
            }
            cx.notify();
        }));
        cx.notify();
    }
}
