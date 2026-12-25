//! This node's pane: its disk, blob store, program state and growth, the Storage they split
//! into with program state by namespace, and its Network as peers and lanes. Each block is a part.
use view::design::Ladder;
use view::methods::refusal::UNKNOWN_REQUEST;
use view::methods::traffic::{HaloCounts, Page};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{self, Cell};
use super::peer;
use crate::queries::Node;
use crate::storage::{Observed, Storage};
use crate::traffic::{Cursor, Shown, Traffic};
use crate::words::{self, bytes, change, duration};
use crate::{Nodes, tell};

const HOUR: i128 = 3_600_000;

pub(super) fn render(node: Node, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let (ladder, theme) = (*ladder, *theme);
    let summary = cx.part("nodes-this", move |view, _, cx| {
        summary(view, &node, &ladder, &theme, cx)
    });
    let storage = cx.part("nodes-storage", move |view, _, cx| {
        storage(&view.storage(), &ladder, &theme, cx)
    });
    let network = cx.part("nodes-traffic", move |view, _, cx| {
        network(view, &ladder, &theme, cx)
    });
    div()
        .flex()
        .flex_col()
        .child(summary)
        .child(storage)
        .child(network)
}

fn summary(
    view: &Nodes,
    node: &Node,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let block = design::section(theme)
        .id("nodes-this")
        .child(peer::head(view, node, ladder, theme, cx));
    let block = match &*view.storage().observed {
        Loadable::Ready(observed) | Loadable::Reloading(observed, _) => {
            block.child(design::figures(figures(observed, ladder, theme), ladder))
        }
        Loadable::Failed(refusal) => block.child(unreported(refusal, ladder, theme, cx)),
        _ => block.child(design::waiting(
            "nodes-storage-loading",
            words::READING_STORAGE,
            theme,
        )),
    };
    block.children(peer::motions(view, node, ladder, theme, cx))
}

fn unreported(
    refusal: &Error,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    if refusal.code == UNKNOWN_REQUEST {
        let words = words::NO_STORAGE.to_owned();
        return parts::unread("nodes-storage-unread", words, theme);
    }
    let why = format!("Storage unavailable: {}", design::sentence(refusal));
    let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| {
        tell(&view.storage, cx, Storage::read);
    });
    design::refused("nodes-storage", why, ladder, theme, retry)
}

fn figures(observed: &Observed, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let page = &observed.page;
    let disk = match &page.disk {
        Some(disk) => {
            let used = disk.total_bytes.saturating_sub(disk.free_bytes);
            let share = parts::share(used, disk.total_bytes);
            div()
                .flex()
                .flex_col()
                .gap(design::space::XXS)
                .child(design::figure(
                    "nodes-figure-disk",
                    words::DISK,
                    format!("{} of {}", bytes(used), bytes(disk.total_bytes)),
                    ladder,
                    theme,
                ))
                .child(
                    design::meter("nodes-figure-disk-meter", "", "", share, ladder, theme).note(
                        format!(
                            "{:.0}% in use · {} available to the node",
                            share * 100.,
                            bytes(disk.available_bytes)
                        ),
                    ),
                )
                .into_any_element()
        }
        None => design::figure(
            "nodes-figure-disk",
            words::DISK,
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note("The filesystem's size is unknown on this platform.")
        .into_any_element(),
    };
    let blobs = &page.blobs;
    let blob_store = design::figure(
        "nodes-figure-blobs",
        words::BLOB_STORE,
        format!("{} live", bytes(blobs.live_bytes)),
        ladder,
        theme,
    )
    .note(format!(
        "{} dead · {} large",
        bytes(blobs.dead_bytes),
        bytes(blobs.framed_bytes)
    ));
    let state = match &observed.counted {
        Some(counted) => {
            let rows = &counted.rows;
            let keys: u64 = rows.rows.iter().map(|row| row.keys).sum();
            let held: u64 = rows
                .rows
                .iter()
                .map(|row| row.key_bytes + row.value_bytes)
                .sum();
            let note = match rows.next.is_none() && counted.after.is_none() {
                true => format!(
                    "{} keys · {}",
                    design::grouped(keys),
                    design::plural(rows.total, "namespace", "namespaces")
                ),
                false => format!(
                    "{} keys in the {} shown of {} namespaces",
                    design::grouped(keys),
                    design::grouped(rows.rows.len() as u64),
                    design::grouped(rows.total)
                ),
            };
            design::figure(
                "nodes-figure-state",
                words::PROGRAM_STATE,
                bytes(held),
                ladder,
                theme,
            )
            .note(note)
        }
        None => design::figure(
            "nodes-figure-state",
            words::PROGRAM_STATE,
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note(COUNTING)
        .waiting(),
    };
    let growth = match observed.growth() {
        Some(growth) => {
            let rate = growth
                .used
                .map(|used| used * HOUR / i128::from(growth.elapsed_ms.max(1)));
            let lasts = growth.available_lasts_ms.map_or_else(
                || "no forecast".to_owned(),
                |lasts| format!("full in {} at that rate", duration(lasts)),
            );
            design::figure(
                "nodes-figure-growth",
                words::GROWTH,
                rate.map_or(words::NO_VALUE.to_owned(), |rate| {
                    format!("{} / h", change(rate))
                }),
                ladder,
                theme,
            )
            .note(format!(
                "since {} ({}) · {lasts}",
                design::clock(growth.since_ms),
                duration(growth.elapsed_ms)
            ))
        }
        None => design::figure(
            "nodes-figure-growth",
            words::GROWTH,
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note("Needs a second observation of this node, taken at the next block."),
    };
    vec![
        disk,
        blob_store.into_any_element(),
        state.into_any_element(),
        growth.into_any_element(),
    ]
}

fn storage(
    storage: &Storage,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let block = design::section(theme)
        .id("nodes-storage")
        .child(design::section_bar(
            parts::title(
                "nodes-storage-title",
                design::row_title(words::STORAGE, ladder, theme),
            ),
            design::quiet("physical bytes on this node's disk", theme),
        ));
    let Some(observed) = storage.observed.ready() else {
        return block;
    };
    let page = &observed.page;
    let workspace: u64 = page
        .workspace
        .iter()
        .filter_map(|entry| entry.allocated_bytes)
        .sum();
    let disk = page.disk.as_ref().map(|disk| {
        let used = disk.total_bytes.saturating_sub(disk.free_bytes);
        parts::split(
            "nodes-storage-disk",
            words::DISK,
            [
                parts::share(workspace.min(used), disk.total_bytes),
                parts::share(used.saturating_sub(workspace), disk.total_bytes),
            ],
            format!("{} of {}", bytes(used), bytes(disk.total_bytes)),
            ladder,
            theme,
        )
    });
    let blobs = &page.blobs;
    let blob_store = parts::split(
        "nodes-storage-blobs",
        words::BLOB_STORE,
        [
            parts::share(blobs.live_bytes, blobs.segment_bytes),
            parts::share(blobs.dead_bytes, blobs.segment_bytes),
        ],
        format!(
            "{} live · {} dead",
            bytes(blobs.live_bytes),
            bytes(blobs.dead_bytes)
        ),
        ladder,
        theme,
    );
    let entries = page.workspace.iter().map(|entry| {
        format!(
            "{} {}",
            entry.name,
            entry.allocated_bytes.map_or("unknown".to_owned(), bytes)
        )
    });
    block
        .children(disk)
        .child(blob_store)
        .child(design::quiet(
            "Dark: the node's workspace / live blobs · grey: the rest in use / dead blobs · light: free",
            theme,
        ))
        .child(design::quiet(
            format!(
                "Workspace (allocated): {} · blob store {} in {} segments, {} records, {} large-blob files · observed {} at block {}",
                entries.collect::<Vec<_>>().join(" · "),
                bytes(blobs.segment_bytes),
                design::grouped(blobs.segments),
                design::grouped(blobs.records),
                design::grouped(blobs.framed_files),
                design::clock(page.observed_at_ms),
                design::grouped(page.tip_height)
            ),
            theme,
        ))
        .child(namespaces(storage, observed, ladder, theme, cx))
}

fn namespaces(
    storage: &Storage,
    observed: &Observed,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let names = ["Namespace", "Program", "Keys", "Bytes"];
    let columns = parts::Columns::of(&names, 4, ladder, cx);
    let header = parts::table_head("nodes-namespaces-head", columns, ladder, theme);
    let Some(counted) = &observed.counted else {
        return div()
            .id("nodes-storage-namespaces")
            .children(header)
            .child(design::waiting("nodes-storage-counting", COUNTING, theme));
    };
    let rows = &counted.rows;
    let lines = rows.rows.iter().enumerate().map(|(index, row)| {
        let owner = match row.programs.is_empty() {
            true => "host".to_owned(),
            false => row
                .programs
                .iter()
                .map(|program| abi::shown_name(program))
                .collect::<Vec<_>>()
                .join(", "),
        };
        parts::table_row(
            format!("nodes-storage-namespace-{index}"),
            columns,
            vec![
                Cell::Words(abi::shown_name(&row.namespace).to_string()),
                Cell::Words(owner),
                Cell::Words(design::grouped(row.keys)),
                Cell::Words(bytes(row.key_bytes + row.value_bytes)),
            ],
            ladder,
            theme,
        )
    });
    let next = rows.next.clone();
    let buttons = div()
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .pt(design::space::XS)
        .child(
            design::button(
                "nodes-storage-first",
                "First",
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| {
                    tell(&view.storage, cx, |storage, cx| storage.turn_to(None, cx))
                }),
            )
            .named("First namespaces")
            .small()
            .enabled(storage.after.is_some()),
        )
        .child(
            design::button(
                "nodes-storage-next",
                "Next",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| {
                    tell(&view.storage, cx, |storage, cx| {
                        storage.turn_to(next.clone(), cx)
                    })
                }),
            )
            .named("Next namespaces")
            .small()
            .enabled(rows.next.is_some()),
        )
        .child(
            design::button(
                "nodes-storage-refresh",
                "Count again",
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| tell(&view.storage, cx, Storage::recount)),
            )
            .named("Count program state again")
            .small()
            .busy(storage.is_recounting()),
        );
    div()
        .id("nodes-storage-namespaces")
        .flex()
        .flex_col()
        .child(design::quiet(
            format!(
                "Program state (logical): the keys and values confirmed state serves, counted {} at block {}.",
                design::clock(counted.at_ms),
                design::grouped(counted.at_height)
            ),
            theme,
        ))
        .children(header)
        .children(lines)
        .child(buttons)
}

fn network(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Stateful<Div> {
    let traffic = view.traffic();
    let page = traffic.page();
    let peers = page
        .and_then(|page| page.as_ref().ok())
        .map_or(String::new(), |page| {
            format!(" {}", design::grouped(page.peers.total))
        });
    let choices = [
        ("nodes-traffic-peers-tab", format!("Peers{peers}")),
        ("nodes-traffic-lanes-tab", "Lanes".to_owned()),
    ]
    .map(|(id, label)| (ElementId::from(id), SharedString::from(label)));
    let picked = Shown::ALL.iter().position(|shown| *shown == traffic.shown);
    let pick = cx.processor(|view: &mut Nodes, index: usize, _window, cx| {
        if let Some(shown) = Shown::ALL.get(index) {
            tell(&view.traffic, cx, |traffic, cx| traffic.show(*shown, cx));
        }
    });
    let block = design::section(theme)
        .id("nodes-traffic")
        .child(design::section_bar(
            parts::title(
                "nodes-traffic-title",
                design::row_title(words::NETWORK, ladder, theme),
            ),
            design::segmented(
                "nodes-traffic-shown",
                "Network table",
                ladder,
                theme,
                picked,
                choices,
                pick,
            ),
        ));
    match page {
        Some(Ok(page)) => tables(view, page, block, ladder, theme, cx),
        Some(Err(refusal)) if refusal.code == UNKNOWN_REQUEST => {
            block.child(design::quiet(words::NO_TRAFFIC, theme))
        }
        Some(Err(refusal)) => {
            let why = format!("Traffic unavailable: {}", design::sentence(refusal));
            let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| {
                tell(&view.traffic, cx, Traffic::retry);
            });
            block.child(design::refused("nodes-traffic", why, ladder, theme, retry))
        }
        None => block.child(design::waiting(
            "nodes-traffic-loading",
            "Reading traffic",
            theme,
        )),
    }
}

fn tables(
    view: &Nodes,
    page: &Page,
    block: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let (traffic, members) = (view.traffic(), view.peers());
    let ask = &traffic.ask;
    let (names, rows, paged, next, first): (Vec<&'static str>, Vec<Vec<Cell>>, bool, _, _) =
        match traffic.shown {
            Shown::Peers => (
                vec!["Peer", "Path", "Signed", "Out", "In"],
                page.peers
                    .rows
                    .iter()
                    .map(|row| {
                        let (out, into) = members.payload(&row.status.key).map_or(
                            (words::NO_VALUE.to_owned(), words::NO_VALUE.to_owned()),
                            |(out, into)| (bytes(out), bytes(into)),
                        );
                        vec![
                            Cell::Key(design::short_hex(&abi::hex(&row.status.key))),
                            Cell::Words(words::path(row)),
                            Cell::Words(
                                row.status
                                    .signed
                                    .map_or(words::NO_VALUE.to_owned(), design::grouped),
                            ),
                            Cell::Words(out),
                            Cell::Words(into),
                        ]
                    })
                    .collect(),
                ask.peer_after.is_some(),
                page.peers
                    .next
                    .clone()
                    .map(|next| Cursor::Peers(Some(next))),
                Cursor::Peers(None),
            ),
            Shown::Lanes => (
                vec!["Lane", "Peer", "Out", "In", "Streams"],
                page.halo
                    .rows
                    .iter()
                    .map(|row| {
                        vec![
                            Cell::Words(row.key.lane.clone()),
                            Cell::Key(design::short_hex(&abi::hex(&row.key.peer))),
                            Cell::Words(bytes(row.counts.bytes_sent)),
                            Cell::Words(bytes(row.counts.bytes_received)),
                            Cell::Words(streams(&row.counts)),
                        ]
                    })
                    .collect(),
                ask.halo_after.is_some(),
                page.halo.next.clone().map(|next| Cursor::Lanes(Some(next))),
                Cursor::Lanes(None),
            ),
        };
    let columns = parts::Columns::of(&names, 3, ladder, cx);
    let header = parts::table_head("nodes-traffic-head", columns, ladder, theme);
    let lines = rows.into_iter().enumerate().map(|(index, cells)| {
        parts::table_row(
            format!("nodes-traffic-row-{index}"),
            columns,
            cells,
            ladder,
            theme,
        )
    });
    let totals = match traffic.shown {
        Shown::Lanes => vec![
            format!(
                "All lanes: out {} · in {} · {} failures · {} datagrams dropped",
                bytes(page.halo.total.bytes_sent),
                bytes(page.halo.total.bytes_received),
                failures(&page.halo.total),
                design::grouped(page.halo.total.datagrams_dropped)
            ),
            format!(
                "Blob transfers: fetching {} started, {} failed · serving {} started, {} failed",
                design::grouped(page.blobs.fetching.started),
                design::grouped(page.blobs.fetching.failed),
                design::grouped(page.blobs.serving.started),
                design::grouped(page.blobs.serving.failed),
            ),
            format!(
                "HTTP: {} requests, {} 4xx, {} 5xx",
                design::grouped(page.http.requests),
                design::grouped(page.http.client_errors),
                design::grouped(page.http.server_errors)
            ),
        ],
        Shown::Peers => Vec::new(),
    };
    block
        .children(header)
        .children(lines)
        .children(pages(
            traffic.shown,
            (paged, next, first),
            ladder,
            theme,
            cx,
        ))
        .children(
            totals
                .into_iter()
                .map(|totals| design::quiet(totals, theme)),
        )
        .child(design::quiet(
            format!(
                "Counts since the node started at block {} ({}). Payload bytes, not wire bytes.",
                design::grouped(page.node_started_at_height),
                design::clock(page.node_started_at_ms)
            ),
            theme,
        ))
}

fn streams(counts: &HaloCounts) -> String {
    format!(
        "{} of {} open",
        design::grouped(counts.streams_active),
        design::grouped(counts.streams_opened)
    )
}

fn failures(counts: &HaloCounts) -> String {
    design::grouped(
        counts.open_failures
            + counts.read_failures
            + counts.write_failures
            + counts.datagram_failures,
    )
}

fn pages(
    shown: Shown,
    (paged, next, first): (bool, Option<Cursor>, Cursor),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let what = match shown {
        Shown::Peers => "peers",
        Shown::Lanes => "lanes",
    };
    let enabled = next.is_some();
    let is_one_page = !(paged | enabled);
    if is_one_page {
        return None;
    }
    let next = next.unwrap_or(first.clone());
    let turns = div()
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .pt(design::space::XS)
        .child(
            design::button(
                "nodes-traffic-first",
                "First",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| {
                    tell(&view.traffic, cx, |traffic, cx| {
                        traffic.turn_to(first.clone(), cx)
                    })
                }),
            )
            .small()
            .named(format!("First {what}"))
            .enabled(paged),
        )
        .child(
            design::button(
                "nodes-traffic-next",
                "Next",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| {
                    tell(&view.traffic, cx, |traffic, cx| {
                        traffic.turn_to(next.clone(), cx)
                    })
                }),
            )
            .small()
            .named(format!("Next {what}"))
            .enabled(enabled),
        );
    Some(turns)
}

const COUNTING: &str = "Counting program state";
