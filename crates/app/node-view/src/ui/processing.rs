//! Slow blocks' processing as stacked phases on the History's block axis, and the selected
//! block's timing, slowest transaction and slowest commit step beneath the charts.
use view::design::{Ladder, Series, Span, Stacks};
use view::methods::{SlowBlock, SlowBlocksPage};
use view::prelude::*;

use super::network::{ceiling, grid, millis, picking, scale};
use crate::Nodes;
use crate::health::{Series as Window, processing::phases};

pub(super) fn chart(
    view: &Nodes,
    window: &Window,
    span: Span,
    cadence: f64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<design::Chart> {
    let Some(Ok(page)) = &window.processing else {
        return None;
    };
    let range = window.range.first..=window.range.last;
    let columns: Vec<(u64, Vec<f64>)> = page
        .blocks
        .iter()
        .filter(|block| range.contains(&block.height))
        .filter_map(|block| {
            let parts = phases(block)?;
            Some((
                block.height,
                parts.iter().map(|(_, ms)| *ms as f64).collect(),
            ))
        })
        .collect();
    let slowest = page
        .blocks
        .iter()
        .filter(|block| range.contains(&block.height))
        .max_by_key(|block| block.total_ms);
    let top = ceiling(
        slowest
            .map_or(0., |block| block.total_ms as f64)
            .max(2. * cadence),
    );
    let picked = view
        .health
        .selected
        .and_then(|height| page.blocks.iter().find(|block| block.height == height));
    let aside = match (picked, slowest) {
        (Some(block), _) => format!(
            "{} at {}",
            millis(block.total_ms as f64),
            design::grouped(block.height)
        ),
        (None, Some(block)) => format!(
            "peak {} at {}",
            millis(block.total_ms as f64),
            design::grouped(block.height)
        ),
        (None, None) => "no slow block in this window".to_owned(),
    };
    let stacks = Stacks {
        columns,
        width: 1,
        top,
    };
    let base = Series {
        points: Vec::new(),
        top,
        step: false,
    };
    let chart = design::chart(
        "history-processing",
        "Processing · slow blocks only",
        base,
        span,
        ladder,
        theme,
    )
    .stacked(stacks)
    .reading("", aside)
    .grid(grid(top, scale))
    .limit(cadence, format!("Cadence {}", millis(cadence)))
    .ticks(design::grouped);
    Some(picking(view, "processing", chart, cx))
}

pub(super) fn details(view: &Nodes, window: &Window, theme: &Theme) -> AnyElement {
    let page = match &window.processing {
        Some(Ok(page)) => page,
        Some(Err(error)) => {
            return design::quiet(
                format!(
                    "Slow-block processing unavailable: {}",
                    design::sentence(error)
                ),
                theme,
            )
            .into_any_element();
        }
        None => {
            return design::quiet("Slow-block processing has not been read.", theme)
                .into_any_element();
        }
    };
    div()
        .id("nodes-processing")
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::quiet(
            "Processing shows only the slow blocks this node remembers; an absent block is unknown, not fast.",
            theme,
        ))
        .child(metadata(page, theme))
        .child(inspector(view.health.selected, page, theme))
        .into_any_element()
}

fn metadata(page: &SlowBlocksPage, theme: &Theme) -> AnyElement {
    let oldest = page
        .oldest_remembered
        .map_or("none".into(), design::grouped);
    design::quiet(
        format!(
            "Observed {} · node started {} at block {} · oldest remembered slow block {oldest} · threshold >{} ms",
            design::date(page.observed_at_ms),
            design::date(page.node_started_at_ms),
            design::grouped(page.node_started_at_height),
            page.block_time_ms,
        ),
        theme,
    )
    .into_any_element()
}

fn inspector(selected: Option<u64>, page: &SlowBlocksPage, theme: &Theme) -> AnyElement {
    let block = selected.and_then(|height| page.blocks.iter().find(|block| block.height == height));
    let Some(block) = block else {
        return design::quiet(
            "No retained processing measurement for the selected block.",
            theme,
        )
        .into_any_element();
    };
    let parts = phases(block);
    let legend = parts.as_ref().map(|parts| {
        parts
            .iter()
            .enumerate()
            .map(|(index, (name, ms))| {
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::XS)
                    .child(
                        div()
                            .size(design::space::SM)
                            .bg(design::shade(theme, index)),
                    )
                    .child(format!("{name}: {ms} ms"))
            })
            .collect::<Vec<_>>()
    });
    div()
        .id("nodes-processing-detail")
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(format!(
            "Block {} · processing {} ms",
            design::grouped(block.height),
            block.total_ms
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(design::space::MD)
                .gap_y(design::space::XXS)
                .children(legend.unwrap_or_default()),
        )
        .children(parts.is_none().then(|| {
            design::quiet(
                "Reported phases exceed the total; this measurement is not stacked.",
                theme,
            )
        }))
        .child(design::quiet(
            format!(
                "Block age at delivery {} ms (outside processing) · preceding {} commands: {} ms (outside processing)",
                block.behind_ms, block.commands, block.commands_ms,
            ),
            theme,
        ))
        .child(design::quiet(
            format!(
                "Within recording: proposer {} ms · history {} ms (not added to the stack again)",
                block.proposer_ms, block.history_ms,
            ),
            theme,
        ))
        .child(slowest(block, theme))
        .into_any_element()
}

fn slowest(block: &SlowBlock, theme: &Theme) -> AnyElement {
    let transaction =
        block
            .slowest
            .as_ref()
            .map_or("Slowest transaction unavailable".into(), |tx| {
                format!(
                    "Slowest transaction: {} · position {} · {} ms · {}",
                    tx.program, tx.position, tx.ms, tx.tx
                )
            });
    let step =
        block
            .commit_step
            .as_ref()
            .map_or("Slowest commit step unavailable".into(), |step| {
                format!(
                    "Slowest commit step: {} · {} · {} ms",
                    step.step,
                    step.program.as_deref().unwrap_or("node"),
                    step.ms
                )
            });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(design::quiet(transaction, theme))
        .child(design::quiet(step, theme))
        .into_any_element()
}
