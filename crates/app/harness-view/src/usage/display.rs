//! Shared agent usage presentation, with reversible filters and paged evidence.
use super::report::Totals;
use super::{Group, Report};
use crate::ui::{caption, panel, waiting};
use crate::{Agents, Screen};
use harness::{UsageKind, UsageRecord};
use view::design::{Ladder, space};
use view::prelude::*;

fn tokens(t: &Totals) -> String {
    let u = t.usage;
    format!(
        "{} input · {} output · {} cache read · {} cache write",
        design::grouped(u.input),
        design::grouped(u.output),
        design::grouped(u.cache_read),
        design::grouped(u.cache_write)
    )
}

fn counts(t: &Totals) -> String {
    format!(
        "{} responses · {} generated tools ({} provider-side) · {} executions · {} refusals · {} summaries · {} retries · {} egress · {} failed events",
        t.responses,
        t.generated_tools,
        t.provider_tools,
        t.tools,
        t.refusals,
        t.summaries,
        t.retries,
        t.egress,
        t.failures
    )
}

pub(crate) fn render(
    view: &Agents,
    agent: u64,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let state = &view.usage;
    let controls = div()
        .flex()
        .flex_wrap()
        .gap(space::SM)
        .child(
            design::field(
                Input::new("usage-from", &state.from, "Start date").placeholder("YYYY-MM-DD"),
                ladder,
                theme,
            )
            .label("Start · UTC"),
        )
        .child(
            design::field(
                Input::new("usage-to", &state.to, "End date").placeholder("YYYY-MM-DD"),
                ladder,
                theme,
            )
            .label("End · excluded"),
        )
        .child(design::button(
            "usage-apply",
            "Apply dates",
            ladder,
            theme,
            cx.listener(|v: &mut Agents, _: &ClickEvent, _, cx| v.usage_apply(cx)),
        ))
        .child(
            design::button(
                "usage-week",
                "This week",
                ladder,
                theme,
                cx.listener(|v: &mut Agents, _: &ClickEvent, _, cx| v.usage_week(cx)),
            )
            .kind(design::Kind::Outline),
        )
        .child(
            design::button(
                "usage-refresh",
                "Refresh usage",
                ladder,
                theme,
                cx.listener(|v: &mut Agents, _: &ClickEvent, _, cx| v.read_usage(cx)),
            )
            .kind(design::Kind::Quiet),
        );
    let mut body = panel("interval-usage", theme.surface, theme)
        .child(design::section_head("usage-heading", "Usage", ladder, theme))
        .child(caption("Monday–Sunday week or a chosen date range. UTC; end date excluded. Refresh to read new activity.", theme))
        .child(controls)
        .children(state.problem.as_ref().map(|problem| caption(problem.clone(), theme)));
    if let Some(status) = waiting("usage", &state.data, cx, theme, ladder) {
        return body.child(status).into_any_element();
    }
    let report = state
        .data
        .ready()
        .filter(|r| r.agent == agent)
        .filter(|r| Some(r.interval) == state.interval);
    let Some(report) = report else {
        return body
            .child(caption("Reading the selected interval…", theme))
            .into_any_element();
    };
    if matches!(&*state.data, Loadable::Reloading(..)) {
        body = body.child(caption("Refreshing usage…", theme));
    }
    let total = Report::totals(report.records.iter());
    body = body.child(div().child(tokens(&total)))
        .child(caption(counts(&total), theme))
        .child(caption(format!("{} historical opening-block events have unavailable attribution and are excluded from additive totals. Failed attempts may have unreported tokens; totals are reported usage, not an invoice.", total.unattributed), theme))
        .child(caption(format!("{} ms execution time (may overlap) · {} ms HTTP round trips, not streamed-work completion", total.work_ms, total.egress_ms), theme))
        .child(caption(format!("Unavailable: {} summary token counts · {} execution timings · {} event outcomes. Historical metadata, retry/failure classification and request evidence were not recorded.", total.unknown_tokens, total.untimed_work, total.unknown_outcomes), theme))
        .child(caption("Response tokens are counted once, including generated tool calls; they are never allocated to each tool. Counts and timing are separate evidence, not additional tokens.", theme));
    if !report.history_complete {
        body = body.child(caption("History is still being indexed. These totals cover only indexed evidence; refresh after indexing completes.", theme));
    }
    if report.records.is_empty() {
        return body
            .child(caption("No recorded activity in this interval.", theme))
            .into_any_element();
    }
    body.child(groups(view, report, cx, theme, ladder))
        .child(records(view, report, cx, theme, ladder))
        .into_any_element()
}

fn groups(
    view: &Agents,
    report: &Report,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let state = &view.usage;
    let mut body = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(caption("Break down by", theme));
    let choices = div().flex().flex_wrap().gap(space::SM).children(
        [Group::Kind, Group::Conversation, Group::Model]
            .into_iter()
            .map(|group| {
                design::button(
                    format!("usage-group-{}", group.label()),
                    group.label(),
                    ladder,
                    theme,
                    cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                        v.usage.group = group;
                        v.usage.filter = None;
                        v.usage.offset = 0;
                        v.usage.group_offset = 0;
                        cx.notify();
                    }),
                )
                .kind(if state.group == group {
                    design::Kind::Outline
                } else {
                    design::Kind::Quiet
                })
            }),
    );
    body = body.child(choices);
    let groups = report.groups(state.group);
    let size = harness::PageRequest::default().limit() as usize;
    for (key, total) in groups.iter().skip(state.group_offset).take(size) {
        let selected = state.filter.as_ref() == Some(key);
        let filter = key.clone();
        body = body
            .child(
                design::button(
                    format!("usage-filter-{key}"),
                    format!("{}{}", if selected { "Selected · " } else { "" }, key),
                    ladder,
                    theme,
                    cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                        v.usage.filter = Some(filter.clone());
                        v.usage.offset = 0;
                        cx.notify();
                    }),
                )
                .kind(if selected {
                    design::Kind::Outline
                } else {
                    design::Kind::Quiet
                }),
            )
            .child(caption(tokens(total), theme))
            .child(caption(
                format!(
                    "{} · {} attribution unavailable",
                    counts(total),
                    total.unattributed
                ),
                theme,
            ));
    }
    if state.group_offset > 0 {
        body = body.child(
            design::button(
                "usage-groups-previous",
                "Previous groups",
                ladder,
                theme,
                cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                    v.usage.group_offset = v.usage.group_offset.saturating_sub(size);
                    cx.notify();
                }),
            )
            .kind(design::Kind::Quiet),
        );
    }
    if state.group_offset + size < groups.len() {
        body = body.child(
            design::button(
                "usage-groups-next",
                "More groups",
                ladder,
                theme,
                cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                    v.usage.group_offset += size;
                    cx.notify();
                }),
            )
            .kind(design::Kind::Quiet),
        );
    }
    body.into_any_element()
}

fn records(
    view: &Agents,
    report: &Report,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let state = &view.usage;
    let selected: Vec<_> = report
        .records
        .iter()
        .rev()
        .filter(|record| {
            state
                .filter
                .as_ref()
                .is_none_or(|key| state.group.key(record) == *key)
        })
        .collect();
    let size = harness::PageRequest::default().limit() as usize;
    let mut body = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(design::section_head(
            "usage-evidence",
            "Call evidence",
            ladder,
            theme,
        ));
    if let Some(filter) = &state.filter {
        body = body
            .child(caption(
                format!(
                    "{} · {} events · {}",
                    filter,
                    selected.len(),
                    tokens(&Report::totals(selected.iter().copied()))
                ),
                theme,
            ))
            .child(
                design::button(
                    "usage-clear-filter",
                    "Show all activity",
                    ladder,
                    theme,
                    cx.listener(|v: &mut Agents, _: &ClickEvent, _, cx| {
                        v.usage.filter = None;
                        v.usage.offset = 0;
                        cx.notify();
                    }),
                )
                .kind(design::Kind::Quiet),
            );
    }
    body = body.child(caption(
        format!(
            "{}–{} of {} events",
            if selected.is_empty() {
                0
            } else {
                state.offset + 1
            },
            (state.offset + size).min(selected.len()),
            selected.len()
        ),
        theme,
    ));
    for record in selected.iter().skip(state.offset).take(size) {
        body = body.child(evidence(view, record, cx, theme, ladder));
    }
    if state.offset > 0 {
        body = body.child(
            design::button(
                "usage-previous",
                "Previous events",
                ladder,
                theme,
                cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                    v.usage.offset = v.usage.offset.saturating_sub(size);
                    cx.notify();
                }),
            )
            .kind(design::Kind::Quiet),
        );
    }
    if state.offset + size < selected.len() {
        body = body.child(
            design::button(
                "usage-next",
                "More events",
                ladder,
                theme,
                cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                    v.usage.offset += size;
                    cx.notify();
                }),
            )
            .kind(design::Kind::Quiet),
        );
    }
    body.into_any_element()
}

fn evidence(
    view: &Agents,
    record: &UsageRecord,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let event = record.event;
    let open = view.usage.open.contains(&event);
    let time = chrono::DateTime::from_timestamp_millis(record.time as i64)
        .map(|t| t.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| record.time.to_string());
    let title = format!(
        "{} · {}",
        if open { "Hide" } else { "Expand" },
        Group::Kind.key(record)
    );
    let mut body = div().flex().flex_col().gap(space::XS).child(
        design::button(
            format!("usage-event-{event}"),
            title,
            ladder,
            theme,
            cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                if !v.usage.open.remove(&event) {
                    v.usage.open.insert(event);
                }
                cx.notify();
            }),
        )
        .kind(design::Kind::Quiet),
    );
    body = body.child(caption(
        format!("Conversation {} · {}", record.conversation, time),
        theme,
    ));
    if !open {
        return body.into_any_element();
    }
    body = body.child(caption(
        format!(
            "Event {} · block {} · frame {} · execution {}",
            event,
            record.height,
            record
                .frame
                .map_or_else(|| "unavailable".into(), |f| f.to_string()),
            record.execution.as_deref().unwrap_or("unavailable")
        ),
        theme,
    ));
    let timing = record.started.zip(record.finished).map_or_else(
        || "Execution timing unavailable".into(),
        |(from, to)| {
            format!(
                "Execution start {from} · finish {to} · {} ms",
                to.saturating_sub(from)
            )
        },
    );
    body = body.child(caption(timing, theme));
    if !record.attribution_known {
        body = body.child(caption("Attribution unavailable: historical opening-block evidence may be inherited. Excluded from additive totals.", theme));
    }
    let detail = match &record.kind {
        UsageKind::Model {
            model,
            usage,
            tools,
        } => format!(
            "Model {model} · input {} · output {} · cache read {} · cache write {}. Generated tools: {}",
            usage.input,
            usage.output,
            usage.cache_read,
            usage.cache_write,
            tools
                .iter()
                .map(|tool| format!("{} ({})", tool.name, tool.id))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        UsageKind::Summary { model, usage } => format!(
            "Summary · model {} · billed usage {}",
            model.as_deref().unwrap_or("unavailable"),
            usage.map_or_else(
                || "unavailable; compacted context size is not billed usage".into(),
                |u| format!(
                    "input {} · output {} · cache read {} · cache write {}",
                    u.input, u.output, u.cache_read, u.cache_write
                )
            )
        ),
        UsageKind::ToolRefusal { id, name } => format!(
            "Tool {name} · call {id} was refused before execution; no execution time or token allocation."
        ),
        UsageKind::Tool { id, name, failed } => format!(
            "Tool {name} · call {id} · {}. Tokens belong to the producing model response, not this execution.",
            outcome(*failed)
        ),
        UsageKind::Retry { reason } => reason.clone(),
        UsageKind::ModelFailure { reason } => reason.clone(),
        UsageKind::Egress { call, request } => format!(
            "{} {} {} · execution {call} · HTTP {} · {} · request {} → answer {} · {} ms round trip (not streamed-work completion)",
            request.service,
            request.method,
            request.target,
            request
                .status
                .map_or_else(|| "unavailable".into(), |s| s.to_string()),
            outcome(request.failed),
            request.started,
            request.answered,
            request.answered.saturating_sub(request.started)
        ),
    };
    let thread = record.conversation;
    body.child(div().child(detail))
        .child(
            design::button(
                format!("usage-conversation-{event}"),
                "Open conversation",
                ladder,
                theme,
                cx.listener(move |v: &mut Agents, _: &ClickEvent, _, cx| {
                    v.go(Screen::Thread(thread), cx)
                }),
            )
            .kind(design::Kind::Outline),
        )
        .into_any_element()
}

fn outcome(failed: Option<bool>) -> &'static str {
    match failed {
        Some(true) => "failed",
        Some(false) => "succeeded",
        None => "outcome unavailable",
    }
}
