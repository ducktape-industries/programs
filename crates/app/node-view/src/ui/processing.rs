//! Slow blocks' processing as stacked phases on the History's block axis, and the picked
//! block's timing, slowest transaction and slowest commit step beneath the charts.
use node_wire::tells::SlowBlock;
use view::design::{Ladder, Series, Span, Stacks};
use view::host;
use view::prelude::*;

use super::network::{self, ceiling, grid, millis, picking, scale};
use crate::Nodes;
use crate::health::processing::{Processing, phases};
use crate::health::{History, Series as Window};

pub(super) fn chart(
    health: &History,
    window: &Window,
    span: Span,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<design::Chart> {
    let page = window.processing.as_ref().ok()?;
    let cadence = window.cadence_ms as f64;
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
    let picked = health
        .picked
        .and_then(|height| page.blocks.iter().find(|block| block.height == height));
    let aside = match (picked, slowest) {
        (Some(block), _) => say!(
            value_at_height,
            value = millis(block.total_ms as f64),
            height = block.height
        ),
        (None, Some(block)) => say!(
            peak_value_at_height,
            value = millis(block.total_ms as f64),
            height = block.height
        ),
        (None, None) => say!(no_slow_block_in_this).to_owned(),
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
        say!(processing_slow_blocks_only),
        base,
        span,
        ladder,
        theme,
    )
    .stacked(stacks)
    .reading("", aside)
    .grid(grid(top, scale))
    .limit(cadence, say!(cadence_cadence, cadence = millis(cadence)))
    .ticks(design::grouped);
    Some(picking(health, "processing", chart, cx))
}

pub(super) fn details(
    health: &History,
    window: &Window,
    answers: &design::Answers,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let page = match &window.processing {
        Ok(page) => page,
        Err(refusal) => {
            if host::stands(refusal) {
                let words = say!(this_node_does_not_report_slow_blocks);
                return design::quiet(words, theme).into_any_element();
            }
            let why = design::sentence(refusal);
            let why = say!(slow_block_processing_unavailable_why, why);
            let trying = health.drawn().get().is_tried();
            let unread = network::unread("nodes-processing", why, trying, ladder, theme, cx);
            return unread.into_any_element();
        }
    };
    div()
        .id("nodes-processing")
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(design::quiet(
            say!(processing_shows_only_slow_blocks),
            theme,
        ))
        .child(metadata(page, theme))
        .child(inspector(health.picked, page, answers, ladder, theme, cx))
        .into_any_element()
}

fn metadata(page: &Processing, theme: &Theme) -> AnyElement {
    let oldest = page
        .oldest_remembered
        .map_or(say!(none).into(), design::grouped);
    design::quiet(
        say!(
            observed_observed_at_ms_node_started_node_started_at_ms,
            observed_at_ms = design::date(page.observed_at_ms),
            node_started_at_ms = design::date(page.node_started_at_ms),
            node_started_at_height = page.node_started_at_height,
            oldest,
            block_time_ms = page.block_time_ms
        ),
        theme,
    )
    .into_any_element()
}

fn inspector(
    picked: Option<u64>,
    page: &Processing,
    answers: &design::Answers,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Nodes>,
) -> AnyElement {
    let Some(picked) = picked else {
        return design::quiet(say!(pick_block_to_see_how), theme).into_any_element();
    };
    let Some(block) = page.blocks.iter().find(|block| block.height == picked) else {
        return design::quiet(say!(this_node_remembers_no_processing), theme).into_any_element();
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
                    .child(say!(name_ms_ms, name, ms))
            })
            .collect::<Vec<_>>()
    });
    div()
        .id("nodes-processing-detail")
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(say!(
            block_height_processing_total_ms_ms,
            height = block.height,
            total_ms = block.total_ms
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(design::space::MD)
                .gap_y(design::space::XXS)
                .children(legend.unwrap_or_default()),
        )
        .children(
            parts
                .is_none()
                .then(|| design::quiet(say!(reported_phases_exceed_total_this), theme)),
        )
        .child(design::quiet(
            say!(
                block_age_at_delivery_behind_ms,
                behind_ms = block.behind_ms,
                commands = block.commands,
                commands_ms = block.commands_ms
            ),
            theme,
        ))
        .child(design::quiet(
            say!(
                within_recording_proposer_proposer_ms_ms,
                proposer_ms = block.proposer_ms,
                history_ms = block.history_ms
            ),
            theme,
        ))
        .child(slowest(block, answers, ladder, theme, cx))
        .into_any_element()
}

fn slowest(
    block: &SlowBlock,
    answers: &design::Answers,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Nodes>,
) -> AnyElement {
    let transaction =
        block
            .slowest
            .as_ref()
            .map_or(say!(slowest_transaction_unavailable).into(), |tx| {
                say!(
                    slowest_transaction_program_position_position,
                    program = tx.program,
                    position = tx.position,
                    ms = tx.ms
                )
            });
    let id = block.slowest.as_ref().map(|tx| {
        let (id, what) = ("nodes-slowest-transaction", say!(transaction_id));
        design::value_to_copy(id, what, tx.tx.clone(), ladder, theme)
            .shown(design::short_hex(&tx.tx))
            .mono()
            .copies(answers, |view: &mut Nodes| &mut view.answers, cx)
    });
    let transaction = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(design::space::SM)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(transaction)
        .children(id);
    let step =
        block
            .commit_step
            .as_ref()
            .map_or(say!(slowest_commit_step_unavailable).into(), |step| {
                say!(
                    slowest_commit_step_step_program,
                    step = step.step,
                    program = step.program.as_deref().unwrap_or(say!(node)),
                    ms = step.ms
                )
            });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(transaction)
        .child(design::quiet(step, theme))
        .into_any_element()
}
