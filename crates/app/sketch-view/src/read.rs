//! Open at a bounded set of object numbers, a page drawn as it lands, and cross the gap with the same
//! stream used live.
use sketch_contract::{Find, Head, Packet, PageRequest, Reason, Snapshot, ask};
use std::collections::BTreeSet;
use view::prelude::*;

const PAGE: u64 = 100;

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(PAGE),
    }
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
    pub fn history(&mut self, reset: bool, cx: &mut Context<Self>) {
        let Some(board) = self.session.route.board else {
            return;
        };
        let e = &mut self.editor;
        e.panel = Panel::History;
        if reset {
            e.history = Default::default();
            e.through = e.number();
        }
        let page = PageRequest {
            after: e.history.next.clone(),
            limit: None,
        };
        let work = cx.host().query(ask::Changes {
            board,
            since: 0,
            through: e.through,
            newest: true,
            details: false,
            page,
        });
        e.history.reading = Some(cx.land(work, |v, result, cx| {
            let list = &mut v.editor.history;
            list.reading = None;
            match result {
                Ok(page) => {
                    list.items.extend(page.items.into_iter().map(|p| p.change));
                    list.next = page.next;
                }
                Err(e) => v.failure(e, cx),
            }
            cx.notify();
        }));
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
                    e.panel = Panel::None;
                    e.target = areas.into_iter().reduce(enclose);
                    e.fit = true;
                }
                Err(err) => e.notice = Some(err.message),
            }
            cx.notify();
        }));
        cx.notify();
    }
}
