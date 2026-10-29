//! The Storage section: physical bytes on the node's filesystem, the blob store's accounting and
//! logical program state, with growth only from this session's observations.
use view::design::Ladder;
use view::methods::refusal::UNKNOWN_REQUEST;
use view::methods::storage::{NamespacePage, StoragePage};
use view::prelude::*;

use crate::Nodes;
use crate::storage::Growth;
use crate::words::{self, bytes, change, duration};

pub(super) fn render(
    view: &Nodes,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let body = match &view.storage.latest {
        Loadable::Ready(page) | Loadable::Reloading(page, _) => {
            observed(view, page, cx, theme, ladder)
        }
        Loadable::Failed(refusal) if refusal.code == UNKNOWN_REQUEST => {
            design::quiet(words::NO_STORAGE, theme).into_any_element()
        }
        Loadable::Failed(refusal) => design::quiet(
            format!("Storage unavailable: {}", design::sentence(refusal)),
            theme,
        )
        .into_any_element(),
        _ => design::quiet("Reading storage…", theme).into_any_element(),
    };
    div()
        .id("nodes-storage")
        .flex()
        .flex_col()
        .gap_3()
        .py_3()
        .child(design::heading("nodes-storage-title", "Storage", 2, theme))
        .child(body)
        .into_any_element()
}

fn observed(
    view: &Nodes,
    page: &StoragePage,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let disk = page.disk.as_ref().map_or_else(
        || "The filesystem's size is unknown on this platform.".to_owned(),
        |disk| {
            format!(
                "Filesystem holding the node: {} total · {} used · {} free · {} available to the node",
                bytes(disk.total_bytes),
                bytes(disk.total_bytes.saturating_sub(disk.free_bytes)),
                bytes(disk.free_bytes),
                bytes(disk.available_bytes)
            )
        },
    );
    let workspace = page.workspace.iter().enumerate().map(|(index, entry)| {
        div()
            .id(ElementId::Name(
                format!("nodes-storage-entry-{index}").into(),
            ))
            .child(format!(
                "{}: {}",
                entry.name,
                entry.allocated_bytes.map_or("unknown".to_owned(), bytes)
            ))
    });
    let blobs = &page.blobs;
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(design::quiet(
            format!(
                "Observed {} at block {}",
                design::clock(page.observed_at_ms),
                design::grouped(page.tip_height)
            ),
            theme,
        ))
        .child(div().id("nodes-storage-disk").child(disk))
        .child(
            div()
                .id("nodes-storage-workspace")
                .flex()
                .flex_col()
                .gap_1()
                .child(design::quiet("On disk in the node's workspace (allocated)", theme))
                .children(workspace),
        )
        .child(div().id("nodes-storage-blobs").child(format!(
            "Blob store: {} in {} segments · {} live in {} records · {} dead until tidied · {} in {} large-blob files",
            bytes(blobs.segment_bytes),
            blobs.segments,
            bytes(blobs.live_bytes),
            blobs.records,
            bytes(blobs.dead_bytes),
            bytes(blobs.framed_bytes),
            blobs.framed_files
        )))
        .child(growth(view.storage.growth(), theme))
        .child(namespaces(view.storage.rows.as_ref(), view.storage.after.is_some(), cx, theme, ladder))
        .into_any_element()
}

fn growth(growth: Option<Growth>, theme: &Theme) -> AnyElement {
    let Some(growth) = growth else {
        return design::quiet(
            "Growth needs a second observation of this node; one is taken at each new block while this section is open.",
            theme,
        )
        .into_any_element();
    };
    let since = format!(
        "since {} ({})",
        design::clock(growth.since_ms),
        duration(growth.elapsed_ms)
    );
    let changed = format!(
        "Observed {since}: filesystem used {} · workspace {} · blob store {}",
        growth.used.map_or("unknown".to_owned(), change),
        growth.workspace.map_or("unknown".to_owned(), change),
        change(growth.blob_store)
    );
    let forecast = match (growth.available_lasts_ms, growth.used) {
        (Some(lasts), _) => format!(
            "At the rate observed {since}, the available space lasts about {}. Every writer to the filesystem counts, and a short window forecasts weakly.",
            duration(lasts)
        ),
        (None, Some(used)) if used <= 0 => {
            format!("Filesystem use did not grow {since}; no forecast.")
        }
        _ => "No forecast: the filesystem's figures are unknown.".to_owned(),
    };
    div()
        .id("nodes-storage-growth")
        .flex()
        .flex_col()
        .gap_1()
        .child(changed)
        .child(design::quiet(forecast, theme))
        .into_any_element()
}

fn namespaces(
    rows: Option<&NamespacePage>,
    paged: bool,
    cx: &mut Context<Nodes>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let title = design::quiet(
        "Program state (logical): the keys and values confirmed state serves. On-disk state above also holds indexes, history and free space.",
        theme,
    );
    let Some(rows) = rows else {
        return div()
            .id("nodes-storage-namespaces")
            .child(title)
            .child(design::quiet("Counting program state…", theme))
            .into_any_element();
    };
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
        div()
            .id(ElementId::Name(
                format!("nodes-storage-namespace-{index}").into(),
            ))
            .child(format!(
                "{} ({owner}) · {} keys · {}",
                abi::shown_name(&row.namespace),
                design::grouped(row.keys),
                bytes(row.key_bytes + row.value_bytes)
            ))
    });
    let next = rows.next.clone();
    let buttons = div()
        .flex()
        .gap_2()
        .child(
            design::button(
                "nodes-storage-first",
                "First",
                ladder,
                theme,
                cx.listener(|view: &mut Nodes, _, _, cx| view.storage_page(None, cx)),
            )
            .enabled(paged),
        )
        .child(
            design::button(
                "nodes-storage-next",
                "Next",
                ladder,
                theme,
                cx.listener(move |view: &mut Nodes, _, _, cx| view.storage_page(next.clone(), cx)),
            )
            .enabled(rows.next.is_some()),
        )
        .child(design::button(
            "nodes-storage-refresh",
            "Refresh",
            ladder,
            theme,
            cx.listener(|view: &mut Nodes, _, _, cx| view.read_storage(true, cx)),
        ));
    div()
        .id("nodes-storage-namespaces")
        .flex()
        .flex_col()
        .gap_1()
        .child(title)
        .child(design::quiet(
            format!(
                "{} of {} namespaces",
                rows.rows.len(),
                design::grouped(rows.total)
            ),
            theme,
        ))
        .children(lines)
        .child(buttons)
        .into_any_element()
}
