//! The Network section: lane, peer and service traffic as cumulative counts, connection apart
//! from signed height.
use view::design::Ladder;
use view::methods::refusal::UNKNOWN_REQUEST;
use view::methods::traffic::{HaloCounts, Page, PeerObservation, PeerPath, TransferCounts};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Nodes;
use crate::traffic::Cursor;
use crate::words::{self, bytes};

pub(super) fn render(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let refresh = design::button(
        "nodes-traffic-refresh",
        "Refresh",
        ladder,
        theme,
        cx.listener(|view: &mut Nodes, _, _, cx| view.read_traffic(cx)),
    );
    let body = match &view.traffic.page {
        Loadable::Ready(page) | Loadable::Reloading(page, _) => {
            observed(view, page, cx, theme, ladder)
        }
        Loadable::Failed(refusal) if refusal.code == UNKNOWN_REQUEST => {
            design::quiet(words::NO_TRAFFIC, theme).into_any_element()
        }
        Loadable::Failed(refusal) => design::quiet(
            format!("Traffic unavailable: {}", design::sentence(refusal)),
            theme,
        )
        .into_any_element(),
        _ => design::quiet("Reading traffic…", theme).into_any_element(),
    };
    div()
        .id("nodes-traffic")
        .flex()
        .flex_col()
        .gap_3()
        .py_3()
        .child(design::heading("nodes-traffic-title", "Network", 2, theme))
        .child(div().flex().child(refresh))
        .child(body)
        .into_any_element()
}

fn observed(
    view: &Nodes,
    page: &Page,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let lanes = page.halo.rows.iter().map(|row| {
        format!(
            "{} · {} · {}",
            row.key.lane,
            design::short_hex(&abi::hex(&row.key.peer)),
            halo(&row.counts)
        )
    });
    let peers = page.peers.rows.iter().map(peer);
    let services = page.egress.rows.iter().map(|row| {
        let counts = &row.counts;
        format!(
            "{} · {} requests · {} in flight · {} failed · {} 4xx · {} 5xx · {} cancelled · sent {} · received {}",
            row.service,
            counts.requests,
            counts.in_flight,
            counts.failed,
            counts.client_errors,
            counts.server_errors,
            counts.cancelled,
            bytes(counts.bytes_sent),
            bytes(counts.bytes_received)
        )
    });
    let http = &page.http;
    let ask = &view.traffic.ask;
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(design::quiet(
            format!(
                "Observed {} at block {} · counted since the node started at block {} ({}). Payload bytes, not wire bytes; blob transfers also travel on lanes.",
                design::clock(page.observed_at_ms),
                design::grouped(page.tip_height),
                design::grouped(page.node_started_at_height),
                design::clock(page.node_started_at_ms)
            ),
            theme,
        ))
        .child(part(
            "nodes-traffic-lanes",
            format!("Lanes · all: {}", halo(&page.halo.total)),
            lanes,
            theme,
        ))
        .child(pages(
            "nodes-traffic-lanes",
            ask.halo_after.is_some(),
            page.halo.next.clone().map(|next| Cursor::Lanes(Some(next))),
            Cursor::Lanes(None),
            cx,
            theme,
            ladder,
        ))
        .child(part(
            "nodes-traffic-peers",
            format!(
                "Peers · {} known. Connection is the transport's view; signed height is the newest vote seen. A connected peer can lag and a lagging signer can be connected.",
                page.peers.total
            ),
            peers,
            theme,
        ))
        .child(pages(
            "nodes-traffic-peers",
            ask.peer_after.is_some(),
            page.peers.next.clone().map(|next| Cursor::Peers(Some(next))),
            Cursor::Peers(None),
            cx,
            theme,
            ladder,
        ))
        .child(part(
            "nodes-traffic-blobs",
            "Blob transfers".into(),
            [
                format!("Fetching · {}", transfers(&page.blobs.fetching)),
                format!("Serving · {}", transfers(&page.blobs.serving)),
            ],
            theme,
        ))
        .child(part(
            "nodes-traffic-http",
            "HTTP served by this node".into(),
            [format!(
                "{} requests · {} in flight · {} completed · {} 4xx · {} 5xx · {} body errors · {} cancelled",
                http.requests,
                http.in_flight,
                http.completed,
                http.client_errors,
                http.server_errors,
                http.body_errors,
                http.cancelled
            )],
            theme,
        ))
        .child(part(
            "nodes-traffic-services",
            format!(
                "Services this node calls · all: {} requests, {} failed",
                page.egress.total.requests, page.egress.total.failed
            ),
            services,
            theme,
        ))
        .child(pages(
            "nodes-traffic-services",
            ask.egress_after.is_some(),
            page.egress.next.clone().map(|next| Cursor::Services(Some(next))),
            Cursor::Services(None),
            cx,
            theme,
            ladder,
        ))
        .into_any_element()
}

fn halo(counts: &HaloCounts) -> String {
    format!(
        "in {} · out {} · {} of {} streams open · {} failures · {} datagrams dropped",
        bytes(counts.bytes_received),
        bytes(counts.bytes_sent),
        counts.streams_active,
        counts.streams_opened,
        counts.open_failures
            + counts.read_failures
            + counts.write_failures
            + counts.datagram_failures,
        counts.datagrams_dropped
    )
}

fn transfers(counts: &TransferCounts) -> String {
    format!(
        "{} started · {} in flight · {} completed · {} unserved · {} failed · {} superseded · {} cancelled",
        counts.started,
        counts.in_flight,
        counts.completed,
        counts.unserved,
        counts.failed,
        counts.superseded,
        counts.cancelled
    )
}

fn peer(peer: &PeerObservation) -> String {
    let connection = match (&peer.paths, peer.local) {
        (_, true) => words::THIS_NODE.to_owned(),
        (None, false) => "connection unknown".to_owned(),
        (Some(paths), false) if paths.is_empty() => "not connected".to_owned(),
        (Some(paths), false) => {
            let paths: Vec<&str> = paths
                .iter()
                .map(|path| match path {
                    PeerPath::Direct => "direct",
                    PeerPath::Relayed => "relayed",
                })
                .collect();
            format!("connected {}", paths.join(" and "))
        }
    };
    let signed = peer
        .status
        .signed
        .map_or("no vote seen".to_owned(), |height| {
            format!("signed {}", design::grouped(height))
        });
    format!(
        "{} · {connection} · {signed}",
        design::short_hex(&abi::hex(&peer.status.key))
    )
}

fn part(
    id: &'static str,
    title: String,
    rows: impl IntoIterator<Item = String>,
    theme: &Theme,
) -> Stateful<Div> {
    let rows = rows.into_iter().enumerate().map(|(index, row)| {
        div()
            .id(ElementId::Name(format!("{id}-{index}").into()))
            .child(row)
    });
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap_1()
        .child(design::quiet(title, theme))
        .children(rows)
}

fn pages(
    id: &'static str,
    paged: bool,
    next: Option<Cursor>,
    first: Cursor,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let enabled = next.is_some();
    let next = next.unwrap_or(first.clone());
    div()
        .flex()
        .gap_2()
        .child(
            design::button(
                ElementId::Name(format!("{id}-first").into()),
                "First",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| view.traffic_page(first.clone(), cx)),
            )
            .enabled(paged),
        )
        .child(
            design::button(
                ElementId::Name(format!("{id}-next").into()),
                "Next",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| view.traffic_page(next.clone(), cx)),
            )
            .enabled(enabled),
        )
        .into_any_element()
}
