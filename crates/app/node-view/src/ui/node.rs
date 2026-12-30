//! This node's pane: what it says of the chain it holds, its disk, blob store, program state and
//! growth, the votes on it, its Network as peers and lanes, what the computer runs, and the Storage they
//! split into with program state by namespace. The node may take long to count that, so it stands last.
use node_wire::traffic::{HaloCounts, Page};
use view::design::Ladder;
use view::host;
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{self, Cell};
use super::{others, peer, taking};
use crate::queries::Node;
use crate::storage::{Counted, Observed, Storage};
use crate::traffic::{Cursor, Shown, Traffic};
use crate::words::{self, bytes};
use crate::{Nodes, is_answered, tell};

/// `runs_for` is the key of a computer whose page says what it runs: one of the reader's own says it beside
/// its switches.
pub(super) fn render(
    view: &Nodes,
    node: Node,
    runs_for: Option<&[u8]>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let (ladder, theme) = (*ladder, *theme);
    let is_a_member = view.member(&node.key).is_some();
    let reads_its_votes = is_a_member && view.reads_the_votes_on(&node);
    let summary = cx.part("nodes-this", move |view, _, cx| {
        summary(view, &node, &ladder, &theme, cx)
    });
    let pane = div().flex().flex_col().child(summary);
    if reads_its_votes | !is_answered(&view.storage().observed) {
        return pane;
    }
    let network = cx.part("nodes-traffic", move |view, _, cx| {
        network(view, &ladder, &theme, cx)
    });
    let pane = pane.child(network);
    if view.traffic().page().is_none() {
        return pane;
    }
    let runs = runs_for.map(|key| others::runs(view, key, &ladder, &theme, cx));
    let pane = pane.children(runs);
    if runs_for.is_some_and(|key| view.reads_what_it_runs(key)) {
        return pane;
    }
    let storage = cx.part("nodes-storage", move |view, _, cx| {
        storage(&view.storage(), &ladder, &theme, cx)
    });
    pane.child(storage)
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
        .child(peer::head(view, node, ladder, theme, cx))
        .children(held(view, ladder, theme, cx));
    let block = match &*view.storage().observed {
        Loadable::Ready(observed) | Loadable::Reloading(observed, _) => {
            let is_refused = view.storage().uncounted().is_some();
            let figures = figures(observed, is_refused, ladder, theme);
            block.child(design::figures(figures, ladder))
        }
        Loadable::Failed(refusal) => {
            let why = say!(
                storage_unavailable_refusal,
                refusal = design::sentence(refusal)
            );
            block.child(unreported("nodes-storage", refusal, why, ladder, theme, cx))
        }
        _ => {
            let id = "nodes-storage-loading";
            let storage = design::coming(id, say!(reading_storage), ladder, theme).inset();
            return block.child(storage.facts(design::placeholder::ROWS).build());
        }
    };
    if view.member(&node.key).is_none() {
        return block;
    }
    block
        .children(taking::block(view, node, ladder, theme, cx))
        .children(peer::motions(view, node, ladder, theme, cx))
}

fn held(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Nodes>,
) -> Option<Stateful<Div>> {
    let tip = view.tip();
    let status = tip.status.ready()?;
    let hash = |id: &'static str, what: &'static str, hash: &[u8]| {
        let whole = abi::hex(hash);
        let short = design::short_hex(&whole);
        design::value_to_copy(id, what, whole, ladder, theme)
            .shown(short)
            .mono()
            .copies(&view.answers, |view: &mut Nodes| &mut view.answers, cx)
    };
    let newest = div()
        .flex()
        .flex_wrap()
        .gap_x(design::space::SM)
        .child(design::grouped(status.height))
        .child(hash("nodes-pane-tip", say!(block_hash), &status.tip));
    let root = hash("nodes-pane-root", say!(state_root), &status.root);
    let contract = status.contract.to_string();
    let founded = design::day(status.time);
    let facts = div()
        .id("nodes-pane-chain")
        .flex()
        .flex_col()
        .child(design::fact(say!(newest_block), newest, ladder, theme))
        .child(design::fact(say!(state_root), root, ladder, theme))
        .child(design::fact(
            say!(contract_version),
            contract,
            ladder,
            theme,
        ))
        .child(design::fact(say!(network_founded), founded, ladder, theme));
    Some(facts)
}

fn unreported(
    name: &str,
    refusal: &Error,
    why: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    if host::stands(refusal) {
        let words = say!(this_node_does_not_report_its).to_owned();
        return parts::unread("nodes-storage-unread", words, theme);
    }
    let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| {
        tell(&view.storage, cx, Storage::read);
    });
    design::refused(name, why, ladder, theme, retry)
}

fn figures(
    observed: &Observed,
    is_refused: bool,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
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
                    say!(disk),
                    say!(
                        used_of_total_bytes,
                        used = bytes(used),
                        total_bytes = bytes(disk.total_bytes)
                    ),
                    ladder,
                    theme,
                ))
                .child(
                    design::meter("nodes-figure-disk-meter", "", "", share, ladder, theme).note(
                        say!(
                            share_in_use_available_bytes_available,
                            share = format_args!("{:.0}", share * 100.),
                            available_bytes = bytes(disk.available_bytes)
                        ),
                    ),
                )
                .into_any_element()
        }
        None => design::figure(
            "nodes-figure-disk",
            say!(disk),
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note(say!(filesystems_size_is_unknown_on))
        .into_any_element(),
    };
    let blobs = &page.blobs;
    let blob_store = design::figure(
        "nodes-figure-blobs",
        say!(blob_store),
        say!(live_bytes_live, live_bytes = bytes(blobs.live_bytes)),
        ladder,
        theme,
    )
    .note(say!(
        dead_bytes_dead_framed_bytes_large,
        dead_bytes = bytes(blobs.dead_bytes),
        framed_bytes = bytes(blobs.framed_bytes)
    ));
    let state = match &observed.counted {
        Some(counted) => {
            let rows = &counted.rows;
            let held: u64 = rows
                .rows
                .iter()
                .map(|row| row.key_bytes + row.value_bytes)
                .sum();
            let note = match rows.next.is_none() && counted.after.is_none() {
                true => {
                    let keys: u64 = rows.rows.iter().map(|row| row.keys).sum();
                    say!(keys_keys_namespaces, keys, total = rows.total)
                }
                false => say!(
                    in_rows_of_total_namespaces,
                    rows = rows.rows.len(),
                    total = rows.total
                ),
            };
            design::figure(
                "nodes-figure-state",
                say!(program_state),
                bytes(held),
                ladder,
                theme,
            )
            .note(note)
        }
        None => {
            let figure = design::figure(
                "nodes-figure-state",
                say!(program_state),
                words::NO_VALUE,
                ladder,
                theme,
            );
            match is_refused {
                true => figure.note(say!(not_counted)),
                false => figure.note(COUNTING).waiting(),
            }
        }
    };
    let growth = match observed.growth() {
        Some(growth) => {
            let (grew, note) = words::grown(&growth);
            design::figure("nodes-figure-growth", say!(growth), grew, ladder, theme).note(note)
        }
        None => design::figure(
            "nodes-figure-growth",
            say!(growth),
            words::NO_VALUE,
            ladder,
            theme,
        )
        .note(say!(known_from_the_next_block)),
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
                design::row_title(say!(storage), ladder, theme),
            ),
            design::quiet(say!(physical_bytes_on_this_nodes), theme),
        ));
    let Some(observed) = storage.observed.ready() else {
        return block;
    };
    let page = &observed.page;
    let counted = observed.counted.as_ref();
    let namespaces = match (counted, storage.uncounted()) {
        (Some(counted), _) => namespaces(storage, counted, ladder, theme, cx),
        (None, Some(refusal)) => {
            let why = say!(not_counted_refusal, refusal = design::sentence(refusal));
            unreported("nodes-storage-count", refusal, why, ladder, theme, cx)
        }
        (None, None) => {
            let id = "nodes-storage-counting";
            let comes = design::coming(id, COUNTING, ladder, theme).inset();
            let comes = comes.facts(2);
            let comes = comes.names(design::Lead::Nothing, design::placeholder::ROWS);
            return block.child(comes.build());
        }
    };
    let disk = page.disk.as_ref().zip(counted).map(|(disk, counted)| {
        let entries = counted.workspace.iter();
        let workspace: u64 = entries.filter_map(|entry| entry.allocated_bytes).sum();
        let used = disk.total_bytes.saturating_sub(disk.free_bytes);
        parts::split(
            "nodes-storage-disk",
            say!(disk),
            [
                parts::share(workspace.min(used), disk.total_bytes),
                parts::share(used.saturating_sub(workspace), disk.total_bytes),
            ],
            say!(
                used_of_total_bytes,
                used = bytes(used),
                total_bytes = bytes(disk.total_bytes)
            ),
            ladder,
            theme,
        )
    });
    let blobs = &page.blobs;
    let blob_store = parts::split(
        "nodes-storage-blobs",
        say!(blob_store),
        [
            parts::share(blobs.live_bytes, blobs.segment_bytes),
            parts::share(blobs.dead_bytes, blobs.segment_bytes),
        ],
        say!(
            live_bytes_live_dead_bytes_dead,
            live_bytes = bytes(blobs.live_bytes),
            dead_bytes = bytes(blobs.dead_bytes)
        ),
        ladder,
        theme,
    );
    let workspace = counted.map(|counted| {
        let entries = counted.workspace.iter().map(|entry| {
            let allocated = entry.allocated_bytes;
            let allocated = allocated.map_or(say!(unknown).to_owned(), bytes);
            format!("{} {allocated}", entry.name)
        });
        design::quiet(
            say!(
                workspace_as_counted,
                workspace = entries.collect::<Vec<_>>().join(" · "),
                at_ms = design::clock(counted.at_ms),
                at_height = counted.at_height
            ),
            theme,
        )
    });
    block
        .children(disk)
        .child(blob_store)
        .child(design::quiet(say!(bars_from_left_disk_nodes), theme))
        .children(workspace)
        .child(design::quiet(
            say!(
                blob_store_as_observed,
                segment_bytes = bytes(blobs.segment_bytes),
                segments = blobs.segments,
                records = blobs.records,
                framed_files = blobs.framed_files,
                observed_at_ms = design::clock(page.observed_at_ms),
                tip_height = page.tip_height
            ),
            theme,
        ))
        .child(namespaces)
}

fn namespaces(
    storage: &Storage,
    counted: &Counted,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let names = [say!(namespace), say!(program), say!(keys), say!(bytes)];
    let columns = parts::Columns::of(&names, 4, ladder, cx);
    let header = parts::table_head("nodes-namespaces-head", columns, ladder, theme);
    let rows = &counted.rows;
    let lines = rows.rows.iter().enumerate().map(|(index, row)| {
        let shown = |name: &String| abi::shown_name(name).to_owned();
        let namespace = shown(&row.namespace);
        let (namespace, owner) = match row.programs.is_empty() {
            true => (Cell::Words(namespace), Cell::Words(say!(host).to_owned())),
            false => (
                Cell::Programs(vec![namespace]),
                Cell::Programs(row.programs.iter().map(shown).collect()),
            ),
        };
        parts::table_row(
            format!("nodes-storage-namespace-{index}"),
            columns,
            vec![
                namespace,
                owner,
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
                say!(first),
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| {
                    tell(&view.storage, cx, |storage, cx| storage.turn_to(None, cx))
                }),
            )
            .named(say!(first_namespaces))
            .small()
            .enabled(storage.after.is_some()),
        )
        .child(
            design::button(
                "nodes-storage-next",
                say!(next),
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| {
                    tell(&view.storage, cx, |storage, cx| {
                        storage.turn_to(next.clone(), cx)
                    })
                }),
            )
            .named(say!(next_namespaces))
            .small()
            .enabled(rows.next.is_some()),
        )
        .child(
            design::button(
                "nodes-storage-refresh",
                say!(count_again),
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| tell(&view.storage, cx, Storage::recount)),
            )
            .named(say!(count_program_state_again))
            .small()
            .busy(storage.is_recounting()),
        );
    div()
        .id("nodes-storage-namespaces")
        .flex()
        .flex_col()
        .child(design::quiet(
            say!(
                program_state_logical_keys_and,
                at_ms = design::clock(counted.at_ms),
                at_height = counted.at_height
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
        .map_or(say!(peers).to_owned(), |page| {
            format!("{} {}", say!(peers), design::grouped(page.peers.total))
        });
    let choices = [
        ("nodes-traffic-peers-tab", peers),
        ("nodes-traffic-lanes-tab", say!(lanes).to_owned()),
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
                design::row_title(say!(network), ladder, theme),
            ),
            design::segmented(
                "nodes-traffic-shown",
                say!(network_table),
                ladder,
                theme,
                picked,
                choices,
                pick,
            ),
        ));
    match page {
        Some(Ok(page)) => tables(view, page, block, ladder, theme, cx),
        Some(Err(refusal)) if host::stands(refusal) => {
            block.child(design::quiet(say!(this_node_does_not_report), theme))
        }
        Some(Err(refusal)) => {
            let why = say!(
                traffic_unavailable_refusal,
                refusal = design::sentence(refusal)
            );
            let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| {
                tell(&view.traffic, cx, Traffic::retry);
            });
            block.child(design::refused("nodes-traffic", why, ladder, theme, retry))
        }
        None => {
            let id = "nodes-traffic-loading";
            let traffic = design::coming(id, say!(reading_traffic), ladder, theme).inset();
            block.child(traffic.facts(design::placeholder::ROWS).build())
        }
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
                vec![say!(peer), say!(path), say!(signed), say!(out), say!(in_)],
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
                vec![say!(lane), say!(peer), say!(out), say!(in_), say!(streams)],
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
            say!(
                all_lanes_out_bytes_sent_in,
                bytes_sent = bytes(page.halo.total.bytes_sent),
                bytes_received = bytes(page.halo.total.bytes_received),
                total = failures(&page.halo.total),
                datagrams_dropped = page.halo.total.datagrams_dropped
            ),
            say!(
                blob_transfers_fetching_started_started,
                started = page.blobs.fetching.started,
                failed = page.blobs.fetching.failed,
                serving = page.blobs.serving.started,
                blobs = page.blobs.serving.failed
            ),
            say!(
                http_requests_requests_client_errors_4xx,
                requests = page.http.requests,
                client_errors = page.http.client_errors,
                server_errors = page.http.server_errors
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
            say!(
                counts_since_node_started_at,
                node_started_at_height = page.node_started_at_height,
                node_started_at_ms = design::clock(page.node_started_at_ms)
            ),
            theme,
        ))
}

fn streams(counts: &HaloCounts) -> String {
    say!(
        streams_active_of_streams_opened_open,
        streams_active = counts.streams_active,
        streams_opened = counts.streams_opened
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
                say!(first),
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| {
                    tell(&view.traffic, cx, |traffic, cx| {
                        traffic.turn_to(first.clone(), cx)
                    })
                }),
            )
            .small()
            .named(say!(first_what, what))
            .enabled(paged),
        )
        .child(
            design::button(
                "nodes-traffic-next",
                say!(next),
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| {
                    tell(&view.traffic, cx, |traffic, cx| {
                        traffic.turn_to(next.clone(), cx)
                    })
                }),
            )
            .small()
            .named(say!(next_what, what))
            .enabled(enabled),
        );
    Some(turns)
}

const COUNTING: Words = crate::sentences::counting_program_state;
