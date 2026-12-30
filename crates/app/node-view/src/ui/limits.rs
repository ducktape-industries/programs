//! On the page of the reader's own computer: how much of it the network may use, and in the page's place
//! the fields that change that (`limits.rs`).
use halo_contract::Share;
use hosting_view::Computer;
use view::Div;
use view::design::{Field, Kind as Press, Ladder};
use view::prelude::*;

use super::computers::{button, cancels, head, moves, network, refusal, verbs};
use super::parts::{self, Elsewhere};
use crate::computers::Read;
use crate::limits::{Entry, KINDS, Kind};
use crate::{Nodes, words};

const CHANGE: &str = "nodes-limits-change";

fn stop(kind: Kind) -> &'static str {
    match kind {
        Kind::Cpus => "nodes-limit-cpus",
        Kind::Memory => "nodes-limit-memory",
        Kind::Disk => "nodes-limit-disk",
    }
}

/// None of a computer that can be held to nothing, as one that starts no program.
pub(super) fn section(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Div> {
    let (share, most) = (&computer.limits.share, computer.limits.most.as_ref());
    let (name, network) = (read.name(&computer.key), network(view));
    let first = most.map(|most| KINDS.into_iter().find(|kind| kind.of(most).is_some()));
    let is_limited = *share != Share::default();
    if first == Some(None) && !is_limited {
        return None;
    }
    let title = words::how_much_may_use(&network);
    let section = design::section(theme).child(head("nodes-computer-limits", title, ladder));
    let limited = is_limited.then(|| figures(share, most, ladder, theme));
    let Some((first, most)) = first.flatten().zip(most) else {
        let waits = design::quiet(words::keeps_no_limit(&name), theme).id("nodes-limits-older");
        return Some(section.children(limited).child(waits));
    };
    let unlimited = || design::quiet(words::no_limit(&network, &name, most), theme);
    let stands = limited.unwrap_or_else(unlimited);
    let key = computer.key.clone();
    let ask = moves(Some(stop(first)), cx, move |view, cx| {
        view.ask_limits(&key, cx)
    });
    let label = match is_limited {
        true => say!(change_limit),
        false => say!(set_limit),
    };
    let ask = button(CHANGE, label, Press::Outline, ask, ladder, theme);
    let ask = ask.enabled(!view.owned.is_busy()).into_any_element();
    let runner = view.runner.program();
    let is_told = |app: &hosting_view::May| runner == Some(app.program.as_str()) && app.runs;
    let used = computer.may.iter().any(is_told);
    let used = used.then(|| parts::opens(view, Elsewhere::Runner, ladder, theme));
    let used = used.flatten().map(IntoElement::into_any_element);
    Some(
        section
            .child(stands)
            .child(verbs([ask].into_iter().chain(used))),
    )
}

fn figures(share: &Share, most: Option<&Share>, ladder: &Ladder, theme: &Theme) -> Div {
    let told = |kind: &Kind| {
        let limit = kind.of(share);
        limit.is_some() | most.is_some_and(|most| kind.of(most).is_some())
    };
    let cells = KINDS.into_iter().filter(told).map(|kind| {
        let id = format!("nodes-limited-{}", stop(kind));
        let limit = words::limit(kind, kind.of(share));
        let figure = design::figure(SharedString::from(id), kind.title(), limit, ladder, theme);
        let of = kind.of(share).and_then(|_| kind.of(most?));
        match of {
            Some(most) => figure.note(words::of_most(kind, most)).into_any_element(),
            None => figure.into_any_element(),
        }
    });
    design::figures(cells.collect(), ladder)
}

fn field(
    view: &Nodes,
    key: &[u8],
    most: &Share,
    entry: &Entry,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let kind = entry.kind;
    let key = key.to_vec();
    let saves = cx.listener(move |view: &mut Nodes, _: &(), _, cx| {
        view.save_limits(key.clone(), cx);
    });
    let input = Input::new(stop(kind), &entry.typed, kind.asked())
        .placeholder(say!(no_limit))
        .disabled(view.owned.is_busy())
        .on_submit(saves);
    let of = kind.of(most).map(|most| words::of_most(kind, most));
    let field = design::field(input, ladder, theme)
        .label(kind.asked())
        .when_some(of, Field::caption)
        .when_some(entry.problem, Field::problem);
    let room = match ladder.touch {
        true => div().w_full(),
        false => div().w(design::widths::COLUMN),
    };
    room.child(field)
}

pub(super) fn asked(
    view: &Nodes,
    read: &Read,
    computer: &Computer,
    entries: &[Entry],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let key = &computer.key;
    let (name, network) = (read.name(key), network(view));
    let most = computer.limits.most.clone().unwrap_or_default();
    let fields = entries.iter();
    let fields = fields.map(|entry| field(view, key, &most, entry, ladder, theme, cx));
    let fields: Vec<Div> = fields.collect();
    let fields = div()
        .flex()
        .flex_wrap()
        .gap(design::space::LG)
        .children(fields);
    let kept = |kind: Kind| kind.of(&most).is_some();
    let then = [
        kept(Kind::Memory).then_some(say!(what_needs_more_memory_is_stopped)),
        kept(Kind::Disk).then_some(say!(old_build_files_are_cleared)),
    ];
    let then = then.into_iter().flatten();
    let unkept: Vec<&str> = (KINDS.into_iter())
        .filter(|kind| !kept(*kind))
        .map(Kind::title)
        .collect();
    let unkept = (!unkept.is_empty()).then(|| words::cannot_be_limited(&name, &unkept.join(", ")));
    let saved = key.clone();
    let save = moves(None, cx, move |view, cx| {
        view.save_limits(saved.clone(), cx)
    });
    let save = button(
        "nodes-limits-save",
        say!(save),
        Press::Primary,
        save,
        ladder,
        theme,
    );
    let save = save.busy(view.owned.is_busy()).into_any_element();
    let cancel = cancels("nodes-limits-no", CHANGE, ladder, theme, cx);
    design::section(theme)
        .child(head(
            "nodes-limits-title",
            words::how_much_of_it(&name, &network),
            ladder,
        ))
        .child(design::quiet(words::shares_this(&name, &network), theme))
        .child(fields)
        .children(then.map(|line| design::quiet(line, theme)))
        .children(unkept.map(|line| design::quiet(line, theme).id("nodes-limits-unkept")))
        .child(verbs([save, cancel]))
        .children(refusal(view, key, false, ladder, theme))
}
