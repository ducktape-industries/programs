//! Slow-block phase bars and the same selected-block inspector on phone and desktop.
use crate::Nodes;
use crate::health::{Series, processing::phases};
use view::methods::{SlowBlock, SlowBlocksPage};
use view::prelude::*;

pub(super) fn render(
    view: &Nodes,
    series: &Series,
    cx: &mut Context<Nodes>,
    theme: &Theme,
) -> AnyElement {
    let page = match &series.processing {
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
    let maximum = page
        .blocks
        .iter()
        .filter(|block| (series.range.first..=series.range.last).contains(&block.height))
        .map(|block| block.total_ms)
        .max()
        .unwrap_or(0);
    let columns = (series.range.first..=series.range.last).map(|height| {
        let block = page.blocks.iter().find(|block| block.height == height);
        let stack = block.and_then(phases).map(|parts| {
            div().flex().flex_col().justify_end().w_full().children(
                parts.into_iter().enumerate().map(|(index, (_, ms))| {
                    div()
                        .w_full()
                        .h(rems(if maximum == 0 {
                            0.
                        } else {
                            (6. * ms as f64 / maximum as f64) as f32
                        }))
                        .bg(color(index, theme))
                }),
            )
        });
        div()
            .id(ElementId::Name(format!("nodes-processing-{height}").into()))
            .flex()
            .flex_col()
            .justify_end()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(if block.is_some() {
                theme.background
            } else {
                theme.border
            })
            .when(Some(height) == view.health.selected, |column| {
                column.border_b_2().border_color(theme.foreground)
            })
            .when(block.is_some(), |column| {
                column
                    .role(Role::Button)
                    .aria_label(format!("Inspect slow block {height}"))
                    .focusable()
                    .on_click(cx.listener(move |view: &mut Nodes, _, _, cx| {
                        view.health.selected = Some(height);
                        cx.notify();
                    }))
            })
            .children(stack)
    });
    div().id("nodes-processing").flex().flex_col().gap_2()
        .child(format!("Slow-block processing (ms) · 0–{maximum}"))
        .child(div().flex().h(rems(6.)).children(columns))
        .child(design::quiet("Only slow blocks remembered by this node. Shaded or absent records are unknown, not zero or proof a block was fast. Tap a measured bar or use the shared Previous/Next controls.", theme))
        .child(metadata(page, theme))
        .child(inspector(view.health.selected, page, theme))
        .into_any_element()
}

fn color(index: usize, theme: &Theme) -> Hsla {
    [
        theme.accent,
        theme.agent,
        theme.link,
        theme.foreground,
        theme.muted,
        theme.primary,
        theme.agent,
        theme.link,
        theme.faint,
    ][index]
}

fn metadata(page: &SlowBlocksPage, theme: &Theme) -> AnyElement {
    let oldest = page
        .oldest_remembered
        .map_or("none".into(), |height| height.to_string());
    design::quiet(format!(
        "Observed {} · node started {} at block {} · oldest remembered slow block {oldest} · threshold >{} ms",
        design::date(page.observed_at_ms), design::date(page.node_started_at_ms),
        page.node_started_at_height, page.block_time_ms,
    ), theme).into_any_element()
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
    let detail = div().id("nodes-processing-detail").flex().flex_col().gap_1()
        .child(format!("Block {} · processing {} ms", block.height, block.total_ms))
        .children(parts.as_ref().map(|parts| parts.iter().enumerate().map(|(index, (name, ms))| {
            div().flex().gap_2()
                .child(div().w_2().h_2().bg(color(index, theme)))
                .child(format!("{name}: {ms} ms"))
        }).collect::<Vec<_>>()).unwrap_or_default())
        .children(parts.is_none().then(|| design::quiet(
            "Reported phases exceed the total; this measurement is not stacked.", theme,
        )))
        .child(design::quiet(format!(
            "Block age at delivery {} ms (outside processing) · preceding {} commands: {} ms (outside processing)",
            block.behind_ms, block.commands, block.commands_ms,
        ), theme))
        .child(design::quiet(format!(
            "Within recording: proposer {} ms · history {} ms (not added to the stack again)",
            block.proposer_ms, block.history_ms,
        ), theme));
    detail.child(slowest(block, theme)).into_any_element()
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
        .gap_1()
        .child(design::quiet(transaction, theme))
        .child(design::quiet(step, theme))
        .into_any_element()
}
