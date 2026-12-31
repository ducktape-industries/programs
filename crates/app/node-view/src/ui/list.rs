//! The list beside the pane (where one page stands, the root): the network, the reader's own computers
//! (`computers.rs`), then every other validator and resident, each a row that picks it, with its state,
//! where it is reached and how it signs, and last the computers that are neither (`others.rs`). A block
//! draws again the rows whose words it moved.
use view::Stateful;
use view::design::{Ladder, Tone};
use view::prelude::*;
use view::{Div, Rems, Toggled};

use super::{computers, network, others, parts};
use crate::queries::Node;
use crate::row::Status;
use crate::storage::Disk;
use crate::tip::Tip;
use crate::words::{self, EpochPlace};
use crate::{Nodes, Pick, Unheard};

pub(crate) const WIDTH: Rems = design::rem(300.);
pub(super) const ADD_ROW: &str = "nodes-add-computer";

pub(super) fn row_key(view: &Nodes, pick: &Pick) -> String {
    let key = match pick {
        Pick::Network | Pick::Meet | Pick::Running(_) => return "nodes-network".to_owned(),
        Pick::Adding => return ADD_ROW.to_owned(),
        Pick::Member(key) | Pick::Computer(key) | Pick::LogAsk(key, _) => key,
    };
    if let Some(own) = view.owned().and_then(|read| read.own(key)) {
        return computers::row_key(&own);
    }
    let mut nodes = view.nodes.ready().into_iter().flatten();
    if let Some(index) = nodes.position(|node| node.is(key)) {
        return format!("nodes-row-{index}");
    }
    let others = view.listed_nowhere_else();
    let other = others.iter().find(|other| other.is(key));
    other.map_or("nodes-network".to_owned(), |other| {
        others::row_key(other.key())
    })
}

pub(super) fn render(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
    let (ladder, theme) = (*ladder, *theme);
    cx.part("nodes-list", move |view, _, cx| {
        let one_page = design::one_page(WIDTH, cx);
        let pane = drawn(view, one_page, &ladder, &theme, cx);
        match one_page {
            true => pane,
            false => pane
                .w(WIDTH)
                .flex_none()
                .border_r_1()
                .border_color(theme.border),
        }
    })
}

fn drawn(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let mut pane = div()
        .id("nodes-list")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll();
    let is_all_to_come = one_page & view.reads_the_members();
    if is_all_to_come {
        return pane.child(members_to_come(ladder, theme));
    }
    if one_page {
        pane = pane.children(summary(view, ladder, theme));
    }
    pane.child(design::section_head(
        "nodes-network-head",
        say!(network),
        ladder,
        theme,
    ))
    .child(network_row(view, one_page, ladder, theme, cx))
    .children(not_live(view, ladder, theme, cx))
    .children(computers::rows(view, one_page, ladder, theme, cx))
    .children(members(view, one_page, ladder, theme, cx))
    .children(others::rows(view, one_page, ladder, theme, cx))
}

fn summary(view: &Nodes, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let tip = view.tip();
    let status = tip.status.ready()?;
    let (time, time_note) = network::block_time(&view.newest(), status);
    let mut cells = vec![
        design::figure(
            "nodes-summary-height",
            say!(height),
            design::grouped(status.height),
            ladder,
            theme,
        )
        .into_any_element(),
        design::figure(
            "nodes-summary-block-time",
            say!(block_time),
            time,
            ladder,
            theme,
        )
        .note(time_note)
        .into_any_element(),
    ];
    if let Some(epoch) = EpochPlace::of(status) {
        cells.push(
            design::figure(
                "nodes-summary-epoch",
                say!(epoch_epoch, epoch = epoch.epoch),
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
                say!(validators),
                say!(synced_of_of, synced, of),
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
pub(super) fn row(
    id: String,
    icon: &'static str,
    title: AnyElement,
    status: AnyElement,
    caption: String,
    under: Vec<AnyElement>,
    picked: Option<bool>,
    pick: Pick,
    (name, says): (String, String),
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
    let head = design::wraps(div().flex().gap_x(design::space::SM), ladder)
        .items_center()
        .justify_between()
        .child(design::one_line(div().min_w_0(), ladder).child(title))
        .child(status);
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(caption_line(caption, ladder, theme))
        .children(under);
    let opens_a_page = picked.is_none();
    let pressed = cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
        view.choose(pick.clone(), cx);
        if opens_a_page & !window.touch() {
            window.focus("nodes-picked-back");
        }
    });
    let row = row
        .child(design::lead(
            design::icon(icon, ladder.icon_row).text_color(theme.muted),
        ))
        .child(words);
    let row = design::pressed(row, ladder)
        .role(Role::Button)
        .aria_label(name)
        .aria_description(says)
        .focusable()
        .on_click(pressed);
    match picked {
        Some(true) => row.aria_toggled(Toggled::True),
        Some(false) => row.aria_toggled(Toggled::False),
        None => row,
    }
}

pub(super) fn caption_line(words: String, ladder: &Ladder, theme: &Theme) -> Div {
    design::row_caption(words, ladder, theme).min_h(ladder.secondary.line_h())
}

pub(super) fn picked(one_page: bool, is_picked: bool) -> Option<bool> {
    (!one_page).then_some(is_picked)
}

pub(super) fn status_to_come(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.retry(cx));
    match view.tip().status.failed() {
        Some(refusal) => {
            let why = design::sentence(refusal);
            design::refused("nodes-status", why, ladder, theme, retry).into_any_element()
        }
        None => {
            let id = "nodes-status-loading";
            let status = design::coming(id, say!(reading_node_status), ladder, theme);
            status
                .rows(design::Lead::Icon, 1)
                .build()
                .into_any_element()
        }
    }
}

fn network_row(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> AnyElement {
    let tip = view.tip();
    let status = match &*tip.status {
        Loadable::Ready(status) | Loadable::Reloading(status, _) => status,
        Loadable::Failed(_) | Loadable::Idle | Loadable::Loading(_) => {
            return status_to_come(view, ladder, theme, cx);
        }
    };
    let answering = tip.answering();
    let tone = if answering { Tone::Good } else { Tone::Danger };
    let caption = [
        say!(block_height, height = status.height),
        say!(
            blocks_of_seconds,
            seconds = format_args!("{:.1}", status.block_time_ms as f64 / 1000.)
        ),
    ];
    let meter = EpochPlace::of(status).map(|epoch| {
        meter(design::meter(
            "nodes-network-epoch",
            say!(epoch_epoch, epoch = epoch.epoch),
            format!("{} / {}", epoch.into, epoch.length),
            parts::share(epoch.into, epoch.length),
            ladder,
            theme,
        ))
        .into_any_element()
    });
    let says = format!("{}. {}", words::pulse(answering), caption.join(", "));
    row(
        "nodes-network".into(),
        "blocks",
        design::row_title(status.chain_id.clone(), ladder, theme).into_any_element(),
        design::status("nodes-pulse", words::pulse(answering), tone, theme).into_any_element(),
        caption.join(" · "),
        meter.into_iter().collect(),
        picked(one_page, matches!(view.pick, Pick::Network | Pick::Meet)),
        Pick::Network,
        (status.chain_id.clone(), says),
        ladder,
        theme,
        cx,
    )
    .into_any_element()
}

fn not_live(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Stateful<Div>> {
    let tip = view.tip();
    let silent = tip
        .silent
        .as_ref()
        .filter(|_| tip.status.ready().is_some())?;
    let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.retry(cx));
    let why = words::live_updates(silent);
    Some(design::refused("nodes-live", why, ladder, theme, retry))
}

fn members_to_come(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::coming("nodes-loading", say!(reading_members), ladder, theme)
        .rows(design::Lead::Icon, design::placeholder::PAGE)
        .build()
}

pub(super) fn members_unread(
    name: &str,
    refusal: &Error,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let retry = cx.listener(|view: &mut Nodes, _: &ClickEvent, _, cx| view.read(cx));
    design::refused(name, design::sentence(refusal), ladder, theme, retry)
}

fn members(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    if view.reads_the_members() | view.reads_the_readers() {
        return vec![members_to_come(ladder, theme).into_any_element()];
    }
    let nodes = match &*view.nodes {
        Loadable::Ready(nodes) | Loadable::Reloading(nodes, _) => nodes,
        Loadable::Failed(refusal) => {
            let unread = members_unread("nodes", refusal, ladder, theme, cx);
            return vec![unread.into_any_element()];
        }
        Loadable::Idle | Loadable::Loading(_) => return Vec::new(),
    };
    if nodes.is_empty() {
        return vec![
            design::empty_state(
                "nodes-empty",
                "server",
                say!(no_members),
                say!(validator_set_of_this_network),
                ladder,
                theme,
            )
            .into_any_element(),
        ];
    }
    let tip = view.tip();
    let mut shown = Vec::new();
    for (validator, id, title, of_the_rest) in [
        (
            true,
            "nodes-validators",
            say!(validators),
            say!(other_validators),
        ),
        (
            false,
            "nodes-residents",
            say!(residents),
            say!(other_residents),
        ),
    ] {
        let in_it = nodes.iter().enumerate();
        let in_it = in_it.filter(|(_, node)| node.validator == validator);
        let (own, group): (Vec<_>, Vec<(usize, &Node)>) =
            in_it.partition(|(_, node)| view.belongs_to_the_reader(&node.listed));
        let unheard = tip.unheard().filter(|_| validator);
        let is_the_readers_alone = !own.is_empty() & group.is_empty();
        if is_the_readers_alone & unheard.is_none() {
            continue;
        }
        let title = match own.is_empty() | group.is_empty() {
            true => title,
            false => of_the_rest,
        };
        let count = (!is_the_readers_alone).then(|| design::grouped(group.len() as u64));
        let head = design::section_head(id, title, ladder, theme);
        shown.push(head.children(count).into_any_element());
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
            let member = Member::of(view, &tip, index, node, one_page);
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
    operator: String,
    disk: Option<Disk>,
    picked: Option<bool>,
}

impl Member {
    fn of(view: &Nodes, tip: &Tip, index: usize, node: &Node, one_page: bool) -> Member {
        let this = tip.is_this(&node.key);
        let cells = tip.cells(node);
        let (status, tone) = match node.validator {
            true => (
                cells.status.word(),
                parts::tone(&cells.status, tip.answering()),
            ),
            false => (say!(doesnt_propose).to_owned(), Tone::Quiet),
        };
        let mut caption = Vec::new();
        if this {
            caption.push(say!(this_node_in_text).to_owned());
        }
        caption.extend(node.address.clone());
        match (&cells.status, cells.signed) {
            (Status::Quiet { since: Some(since) }, _) => {
                caption.push(say!(last_signed_since, since = *since))
            }
            (_, Some(signed)) => caption.push(say!(signed_signed, signed)),
            _ => {}
        }
        if let Some(path) = view.peers().path(&node.key).filter(|_| !this) {
            caption.push(path);
        }
        let disk = this.then(|| view.storage().disk()).flatten();
        Member {
            index,
            key: node.key.clone(),
            status,
            tone,
            caption: caption.join(" · "),
            operator: view.operator(node).unwrap_or_default(),
            disk,
            picked: picked(one_page, view.picks(|key| node.is(key))),
        }
    }

    fn row(self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Memo {
        let (ladder, theme) = (*ladder, *theme);
        let id = format!("nodes-row-{}", self.index);
        cx.memo(id, self.clone(), move |_, _, cx| {
            self.clone().drawn(&ladder, &theme, cx)
        })
    }

    fn drawn(self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Stateful<Div> {
        let index = self.index;
        let in_use = match self.disk {
            Some(Disk::InUse(percent)) => format!("{} {percent}%", say!(storage)),
            Some(Disk::Coming) | None => String::new(),
        };
        let says = [
            self.status.clone(),
            self.operator.clone(),
            self.caption.replace(" · ", ", "),
            in_use,
        ];
        let says = says.into_iter().filter(|says| !says.is_empty());
        let says = says.collect::<Vec<String>>().join(". ");
        let status = design::status(
            ElementId::named_usize("nodes-status-word", index),
            self.status,
            self.tone,
            theme,
        );
        let operator = caption_line(self.operator, ladder, theme)
            .id(ElementId::Name(format!("nodes-operator-{index}").into()))
            .into_any_element();
        let disk = self.disk.map(|disk| storage_meter(disk, ladder, theme));
        let short = design::short_hex(&abi::hex(&self.key));
        row(
            format!("nodes-row-{index}"),
            "server",
            design::row_title(short.clone(), ladder, theme)
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.secondary)
                .into_any_element(),
            status.into_any_element(),
            self.caption,
            [operator].into_iter().chain(disk).collect(),
            self.picked,
            Pick::Member(self.key),
            (short, says),
            ladder,
            theme,
            cx,
        )
    }
}

/// What the row of a computer of the reader's says of the seat it has too.
pub(super) fn seat(view: &Nodes, node: &Node) -> String {
    let status = view.tip().cells(node).status.word();
    match node.validator {
        true if status.is_empty() => say!(validator).to_owned(),
        true => format!("{} · {status}", say!(validator)),
        false => say!(resident).to_owned(),
    }
}

pub(super) fn storage_meter(disk: Disk, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let percent = match disk {
        Disk::Coming => 0,
        Disk::InUse(percent) => percent,
    };
    let meter = meter(design::meter(
        "nodes-row-storage",
        say!(storage),
        format!("{percent}%"),
        f32::from(percent) / 100.,
        ladder,
        theme,
    ));
    match disk {
        Disk::Coming => meter.invisible().into_any_element(),
        Disk::InUse(_) => meter.into_any_element(),
    }
}

fn meter(meter: design::Meter) -> Div {
    div().pt(design::space::XS).child(meter)
}
