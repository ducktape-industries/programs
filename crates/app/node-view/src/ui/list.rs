//! The list beside the pane (on a phone, the root page): the network, then every validator and
//! resident, each a row that picks it, with its state, where it is reached and how it signs. A block
//! draws again the rows whose words it moved.
use view::Stateful;
use view::design::{Ladder, Tone};
use view::prelude::*;
use view::{Div, Toggled};

use super::{network, parts};
use crate::queries::Node;
use crate::row::Status;
use crate::storage::Observed;
use crate::tip::Tip;
use crate::words::{self, EpochPlace};
use crate::{Nodes, Pick, Unheard};

pub(super) fn render(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
    let (ladder, theme) = (*ladder, *theme);
    cx.part("nodes-list", move |view, _, cx| {
        let pane = drawn(view, &ladder, &theme, cx);
        match ladder.touch {
            true => pane,
            false => pane
                .w(design::rem(300.))
                .flex_none()
                .border_r_1()
                .border_color(theme.border),
        }
    })
}

fn drawn(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Stateful<Div> {
    let mut pane = div()
        .id("nodes-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll();
    if ladder.touch {
        pane = pane.children(summary(view, ladder, theme));
    }
    pane.child(design::section_head(
        "nodes-network-head",
        words::NETWORK,
        ladder,
        theme,
    ))
    .child(network_row(view, ladder, theme, cx))
    .children(members(view, ladder, theme, cx))
}

fn summary(view: &Nodes, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let tip = view.tip();
    let status = tip.status.ready()?;
    let (time, _) = network::block_time(&view.history(), status);
    let mut cells = vec![
        design::figure(
            "nodes-summary-height",
            words::HEIGHT,
            design::grouped(status.height),
            ladder,
            theme,
        )
        .into_any_element(),
        design::figure(
            "nodes-summary-block-time",
            words::BLOCK_TIME,
            time,
            ladder,
            theme,
        )
        .into_any_element(),
    ];
    if let Some(epoch) = EpochPlace::of(status) {
        cells.push(
            design::figure(
                "nodes-summary-epoch",
                format!("Epoch {}", design::grouped(epoch.epoch)),
                format!("{} / {}", epoch.into, epoch.length),
                ladder,
                theme,
            )
            .into_any_element(),
        );
    }
    if let Some((synced, of)) = network::synced(view) {
        cells.push(
            design::figure(
                "nodes-summary-validators",
                words::VALIDATORS,
                format!("{} of {}", design::grouped(synced), design::grouped(of)),
                ladder,
                theme,
            )
            .note(words::IN_SYNC)
            .into_any_element(),
        );
    }
    Some(
        div()
            .id("nodes-summary")
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(design::figures(cells, ladder)),
    )
}

#[allow(clippy::too_many_arguments)]
fn row(
    id: String,
    icon: &'static str,
    title: AnyElement,
    status: AnyElement,
    caption: String,
    under: Vec<AnyElement>,
    picked: Option<bool>,
    pick: Pick,
    label: String,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let row = design::row(id, ladder, theme)
        .flex_none()
        .items_start()
        .min_h(ladder.row_tall);
    let row = match picked {
        Some(true) => row.bg(theme.accent_soft),
        _ => row,
    };
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(design::space::SM)
        .child(div().min_w_0().truncate().child(title))
        .child(status);
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(design::row_caption(caption, ladder, theme))
        .children(under);
    let pressed =
        cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| view.choose(pick.clone(), cx));
    let row = row
        .child(design::lead(
            design::icon(icon, ladder.icon_row).text_color(theme.muted),
        ))
        .child(words);
    let row = design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .on_click(pressed);
    match picked {
        Some(true) => row.aria_toggled(Toggled::True),
        Some(false) => row.aria_toggled(Toggled::False),
        None => row,
    }
}

fn picked(view: &Nodes, ladder: &Ladder, pick: &Pick) -> Option<bool> {
    (!ladder.touch).then(|| view.pick == *pick)
}

fn network_row(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let tip = view.tip();
    let status = match &*tip.status {
        Loadable::Ready(status) | Loadable::Reloading(status, _) => status,
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.retry(cx));
            return design::refused(
                "nodes-status",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element();
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return design::waiting("nodes-status-loading", words::READING_STATUS, theme)
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .into_any_element();
        }
    };
    let answering = tip.answering();
    let tone = if answering { Tone::Good } else { Tone::Danger };
    let mut caption = vec![
        format!("block {}", design::grouped(status.height)),
        format!("{:.1} s blocks", status.block_time_ms as f64 / 1000.),
    ];
    if let Some(motions) = view.voting.motions.ready() {
        caption.push(design::plural(
            motions.waiting.len() as u64,
            "motion",
            "motions",
        ));
    }
    let meter = EpochPlace::of(status).map(|epoch| {
        meter(design::meter(
            "nodes-network-epoch",
            format!("Epoch {}", design::grouped(epoch.epoch)),
            format!("{} / {}", epoch.into, epoch.length),
            parts::share(epoch.into, epoch.length),
            ladder,
            theme,
        ))
    });
    let silent = (!answering).then(|| {
        let said = words::live_updates(tip.silent.as_ref());
        design::row_caption(said, ladder, theme)
            .whitespace_normal()
            .into_any_element()
    });
    row(
        "nodes-network".into(),
        "blocks",
        design::row_title(status.chain_id.clone(), ladder, theme).into_any_element(),
        design::status("nodes-pulse", words::pulse(answering), tone, theme).into_any_element(),
        caption.join(" · "),
        silent.into_iter().chain(meter).collect(),
        picked(view, ladder, &Pick::Network),
        Pick::Network,
        format!("Show {}", status.chain_id),
        ladder,
        theme,
        cx,
    )
    .into_any_element()
}

fn members(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    let nodes = match &*view.nodes {
        Loadable::Ready(nodes) | Loadable::Reloading(nodes, _) => nodes,
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.read(cx));
            return vec![
                design::refused("nodes", design::sentence(refusal), ladder, theme, retry)
                    .into_any_element(),
            ];
        }
        Loadable::Idle | Loadable::Loading(_) => {
            return vec![
                design::waiting("nodes-loading", words::READING_MEMBERS, theme)
                    .px(design::space::BLOCK)
                    .py(design::space::SM)
                    .into_any_element(),
            ];
        }
    };
    if nodes.is_empty() {
        return vec![
            design::empty_state(
                "nodes-empty",
                "server",
                words::NO_MEMBERS,
                words::NO_MEMBERS_WHY,
                ladder,
                theme,
            )
            .into_any_element(),
        ];
    }
    let tip = view.tip();
    let mut shown = Vec::new();
    for (validator, id, title) in [
        (true, "nodes-validators", words::VALIDATORS),
        (false, "nodes-residents", words::RESIDENTS),
    ] {
        let group: Vec<(usize, &Node)> = nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.validator == validator)
            .collect();
        shown.push(
            design::section_head(id, title, ladder, theme)
                .child(design::grouped(group.len() as u64))
                .into_any_element(),
        );
        let unheard = tip.unheard().filter(|_| validator);
        if let Some(why) = unheard {
            let id = match why {
                Unheard::NotVoting => "nodes-no-votes",
                Unheard::NoNetwork => "nodes-no-network",
            };
            shown.push(
                design::quiet(words::unheard(why), theme)
                    .id(id)
                    .px(design::space::BLOCK)
                    .pb(design::space::XS)
                    .into_any_element(),
            );
        }
        for (index, node) in group {
            let member = Member::of(view, &tip, index, node, ladder);
            shown.push(member.row(ladder, theme, cx).into_any_element());
        }
    }
    shown
}

#[derive(Clone, PartialEq)]
struct Member {
    index: usize,
    key: Vec<u8>,
    status: String,
    tone: Tone,
    caption: String,
    operator: Option<String>,
    disk_percent: Option<u8>,
    picked: Option<bool>,
}

impl Member {
    fn of(view: &Nodes, tip: &Tip, index: usize, node: &Node, ladder: &Ladder) -> Member {
        let this = tip.is_this(node);
        let cells = tip.cells(node);
        let (status, tone) = match node.validator {
            true => (
                cells.status.word(),
                parts::tone(&cells.status, tip.answering()),
            ),
            false => (words::DOESNT_PROPOSE.to_owned(), Tone::Quiet),
        };
        let mut caption = Vec::new();
        if this {
            caption.push(words::THIS_NODE.to_owned());
        }
        caption.push(node.shown_address().to_owned());
        match (&cells.status, cells.signed) {
            (Status::Quiet { since: Some(since) }, _) => {
                caption.push(format!("last signed {}", design::grouped(*since)))
            }
            (_, Some(signed)) => caption.push(format!("signed {}", design::grouped(signed))),
            _ => {}
        }
        if let Some(path) = view.peers().path(&node.key).filter(|_| !this) {
            caption.push(path);
        }
        let disk_percent = this.then(|| {
            let storage = view.storage();
            storage.observed.ready().and_then(Observed::percent_in_use)
        });
        Member {
            index,
            key: node.key.clone(),
            status,
            tone,
            caption: caption.join(" · "),
            operator: view.operator(node),
            disk_percent: disk_percent.flatten(),
            picked: picked(view, ladder, &Pick::Member(node.key.clone())),
        }
    }

    fn row(self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
        let (ladder, theme) = (*ladder, *theme);
        let id = format!("nodes-row-{}", self.index);
        cx.memo(id, self.clone(), move |_, _, cx| {
            self.drawn(&ladder, &theme, cx)
        })
    }

    fn drawn(self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Stateful<Div> {
        let index = self.index;
        let status = design::status(
            ElementId::named_usize("nodes-status-word", index),
            self.status,
            self.tone,
            theme,
        );
        let operator = self.operator.map(|operator| {
            design::row_caption(operator, ladder, theme)
                .id(ElementId::Name(format!("nodes-operator-{index}").into()))
                .into_any_element()
        });
        let disk = (self.disk_percent).map(|percent| storage_meter(percent, ladder, theme));
        let short = design::short_hex(&abi::hex(&self.key));
        row(
            format!("nodes-row-{index}"),
            "server",
            design::row_title(short.clone(), ladder, theme)
                .font_family(design::fonts::FAMILY_MONO)
                .into_any_element(),
            status.into_any_element(),
            self.caption,
            operator.into_iter().chain(disk).collect(),
            self.picked,
            Pick::Member(self.key),
            format!("Show {short}"),
            ladder,
            theme,
            cx,
        )
    }
}

fn storage_meter(percent: u8, ladder: &Ladder, theme: &Theme) -> AnyElement {
    meter(design::meter(
        "nodes-row-storage",
        words::STORAGE,
        format!("{percent}%"),
        f32::from(percent) / 100.,
        ladder,
        theme,
    ))
}

fn meter(meter: design::Meter) -> AnyElement {
    div().pt(design::space::XS).child(meter).into_any_element()
}
