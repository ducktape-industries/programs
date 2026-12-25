//! The Storage block of the network's pane: where its files are, each storage with how it does, and
//! the pages it opens: one storage, taking it out, and bringing every file back to validators.
use abi::stowed::{Amount, Stowage};
use blobs_contract::storage::Storage;
use view::design::{Kind, Ladder, Tone};
use view::prelude::*;
use view::{Div, Memo, Stateful};

use super::parts;
use crate::Nodes;
use crate::storages::{self, Doing, Kept, Listed, Page};
use crate::voting::Asked;
use crate::words::{self, bytes};

mod form;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn clicked(
    cx: &mut Context<Nodes>,
    does: impl Fn(&mut Nodes, &mut Context<Nodes>) + 'static,
) -> Click {
    Box::new(cx.listener(move |view: &mut Nodes, _: &ClickEvent, _, cx| does(view, cx)))
}

fn button(
    id: impl Into<ElementId>,
    label: &'static str,
    kind: Kind,
    press: Click,
    ladder: &Ladder,
    theme: &Theme,
) -> design::Button<Click> {
    design::button(id, label, ladder, theme, press).kind(kind)
}

fn verbs(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .pt(design::space::XS)
        .children(buttons)
}

fn told(words: impl Into<SharedString>, tone: Hsla, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(tone)
        .child(words.into())
}

fn head(title: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    design::section_bar(design::row_title(title, ladder, theme), div())
}

pub(super) fn title(view: &Nodes, page: &Page) -> String {
    match page {
        Page::Form => match &view.storages.draft.changes {
            Some(name) => name.clone(),
            None => words::ADD_STORAGE.to_owned(),
        },
        Page::One(name) | Page::TakeOut(name) => name.clone(),
        Page::List | Page::BringBack => words::STORAGE.to_owned(),
    }
}

/// The page the block opened, in place of the pane; none while the block is one of its sections.
pub(super) fn page(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Memo> {
    let kept = view.kept()?;
    let stands = match &view.storages.page {
        Page::List => false,
        Page::Form | Page::BringBack => true,
        Page::One(name) | Page::TakeOut(name) => kept.named(name).is_some(),
    };
    let (ladder, theme) = (*ladder, *theme);
    let drawn = move |view: &mut Nodes, _: &mut Window, cx: &mut Context<Nodes>| {
        paged(view, &ladder, &theme, cx).unwrap_or_else(|| div().id("nodes-storages-page"))
    };
    stands.then(|| cx.part("nodes-storages-page", drawn))
}

fn paged(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Stateful<Div>> {
    let kept = view.kept()?;
    let named = |name: &str| kept.named(name);
    let section = design::section(theme).id("nodes-storages-page");
    match &view.storages.page {
        Page::List => None,
        Page::Form => Some(form::render(view, section, ladder, theme, cx)),
        Page::One(name) => {
            named(name).map(|listed| one(view, kept, listed, section, ladder, theme, cx))
        }
        Page::TakeOut(name) => {
            named(name).map(|listed| take_out(view, kept, listed, section, ladder, theme, cx))
        }
        Page::BringBack => Some(bring_back(view, section, ladder, theme, cx)),
    }
}

/// The block; none where the network's `blobs` takes no storages.
pub(super) fn block(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Memo> {
    let takes_none = view.storages.kept.ready().is_some_and(Option::is_none);
    let (ladder, theme) = (*ladder, *theme);
    let drawn = move |view: &mut Nodes, _: &mut Window, cx: &mut Context<Nodes>| {
        stored(view, &ladder, &theme, cx).unwrap_or_else(|| div().id("nodes-storages"))
    };
    (!takes_none).then(|| cx.part("nodes-storages", drawn))
}

fn stored(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<Stateful<Div>> {
    let section =
        design::section(theme)
            .id("nodes-storages")
            .child(head(words::STORAGE, ladder, theme));
    match &*view.storages.kept {
        Loadable::Ready(kept) | Loadable::Reloading(kept, _) => {
            let kept = kept.as_ref()?;
            Some(match kept.each.is_empty() {
                true => none_yet(view, kept, section, ladder, theme, cx),
                false => listed(view, kept, section, ladder, theme, cx),
            })
        }
        Loadable::Failed(refusal) => {
            Some(section.child(design::quiet(design::sentence(refusal), theme)))
        }
        Loadable::Idle | Loadable::Loading(_) => Some(section.child(design::waiting(
            "nodes-storages-loading",
            words::READING_STORAGES,
            theme,
        ))),
    }
}

fn none_yet(
    view: &Nodes,
    kept: &Kept,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let section = section
        .child(design::quiet(words::NO_STORAGES, theme))
        .child(design::quiet(words::A_STORAGE, theme))
        .children(gathering(view, kept, ladder, theme));
    if !view.voting.votes() {
        return section.child(design::quiet(words::VOTERS_ADD, theme));
    }
    let safe = kept.readers.is_empty();
    let first = (!safe).then(|| words::update_first(&kept.readers));
    section
        .children(first.map(|words| told(words, theme.warning, ladder)))
        .child(adds(
            (words::ADD_STORAGE, Kind::Primary, safe),
            ladder,
            theme,
            cx,
        ))
}

fn adds(
    (label, kind, enabled): (&'static str, Kind, bool),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let press = clicked(cx, |view, cx| view.add_storage(cx));
    let add = button("nodes-storage-add", label, kind, press, ladder, theme).enabled(enabled);
    verbs([add.into_any_element()])
}

fn listed(
    view: &Nodes,
    kept: &Kept,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let stowed = view.stowed();
    let doing: Vec<Doing> = (kept.each.iter())
        .map(|listed| kept.doing(listed, stowed.stowage.ready()))
        .collect();
    let mut section = section.children(amounts(view, kept, &doing, ladder, theme));
    for (listed, doing) in kept.each.iter().zip(&doing) {
        section = section.child(row(view, kept, listed, doing, ladder, theme, cx));
    }
    let moving = doing.contains(&Doing::Taking) || doing.contains(&Doing::Giving);
    let section = section
        .children(gathering(view, kept, ladder, theme))
        .children(moving.then(|| design::quiet(words::WORKS_MEANWHILE, theme)))
        .children(only_one(view, kept).map(|words| told(words, theme.warning, ladder)));
    if !view.voting.votes() {
        return section.child(design::quiet(
            format!("{}.", words::rule(kept.copies)),
            theme,
        ));
    }
    section
        .child(form::copies(
            view,
            kept.copies,
            kept.each.len(),
            ladder,
            theme,
            cx,
        ))
        .child(adds(
            (words::ADD_ANOTHER, Kind::Outline, true),
            ladder,
            theme,
            cx,
        ))
        .children(form::picker_list(view, ladder, theme, cx))
}

fn only_one(view: &Nodes, kept: &Kept) -> Option<String> {
    let gone = view.stowed().stowage.ready()?.gone.blobs;
    let [only] = kept.each.as_slice() else {
        return None;
    };
    (gone > 0).then(|| words::only_one(&only.storage.name))
}

fn amounts(
    view: &Nodes,
    kept: &Kept,
    doing: &[Doing],
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let stowed = view.stowed();
    let Some(stowage) = stowed.stowage.ready() else {
        let unread = stowed.stowage.failed().map(design::sentence);
        let unread = unread.map(|why| design::quiet(why, theme).into_any_element());
        return unread.into_iter().collect();
    };
    let gives = doing.contains(&Doing::Giving);
    let (here, gone) = (stowage.here.bytes, stowage.gone.bytes);
    let shown = match (gives, kept.copies) {
        (true, _) => vec![
            (words::BACK_HERE, here, ""),
            (words::ONLY_IN_STORAGE, gone, words::OFF_THIS_NODE),
        ],
        (false, 0) => vec![(words::ON_THIS_NODE, here, "")],
        (false, _) => vec![
            (words::IN_STORAGE, gone, words::OFF_THIS_NODE),
            (words::NOT_MOVED, here, words::STILL_HERE),
        ],
    };
    let figures = shown.iter().map(|&(label, amount, note)| {
        let id = SharedString::from(format!("nodes-storages-{label}"));
        let figure = design::figure(id, label, bytes(amount), ladder, theme);
        match note.is_empty() || amount == 0 {
            true => figure.into_any_element(),
            false => figure.note(note).into_any_element(),
        }
    });
    let mut parts = vec![design::figures(figures.collect(), ladder).into_any_element()];
    let moves = match (gives, kept.copies) {
        (true, _) => gone > 0,
        (false, 0) => false,
        (false, _) => here > 0,
    };
    let stands = doing.iter().any(|doing| matches!(doing, Doing::Stopped(_)));
    if moves && !stands {
        let share = parts::share(shown[0].1, here + gone);
        let colour = theme.foreground;
        let bar = design::bar("nodes-storages-moved", words::MOVED, share, colour, theme);
        parts.push(bar.into_any_element());
    }
    if !kept.counted() {
        parts.push(design::quiet(words::COUNTING, theme).into_any_element());
    }
    parts
}

fn state(doing: &Doing) -> Option<(&'static str, Tone)> {
    match doing {
        Doing::Stopped(_) => Some((words::STOPPED, Tone::Danger)),
        Doing::Taking => Some((words::TAKING, Tone::Warning)),
        Doing::Giving => Some((words::GIVING, Tone::Warning)),
        Doing::Full => Some((words::FULL, Tone::Good)),
        Doing::Unknown => None,
    }
}

fn node_words(view: &Nodes, node: &[u8]) -> String {
    match view.stowed().is_told_by(node) {
        true => words::THIS_NODE.to_owned(),
        false => format!("node {}", design::short_hex(&abi::hex(node))),
    }
}

fn whereabouts(view: &Nodes, kept: &Kept, storage: &Storage) -> String {
    let kind = kept.kind(&storage.program);
    format!("{kind}, run by {}", node_words(view, &storage.node))
}

fn row(
    view: &Nodes,
    kept: &Kept,
    listed: &Listed,
    doing: &Doing,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let storage = &listed.storage;
    let name = storage.name.clone();
    let opens = clicked(cx, move |view, cx| {
        view.storage_page_shown(Page::One(name.clone()), cx);
    });
    let word = state(doing).map(|(word, tone)| {
        let id = SharedString::from(format!("nodes-storage-state-{}", storage.name));
        design::status(id, word, tone, theme).text_type(ladder.secondary)
    });
    let held = view.stowed().stowage.ready().map(|stowage| {
        let (held, lacked) = held(stowage, listed);
        design::row_caption(words::has(held.bytes, lacked.bytes), ladder, theme)
    });
    let line = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().flex_1().min_w_0().child(design::row_title(
            storage.name.clone(),
            ladder,
            theme,
        )))
        .children(word)
        .child(design::chevron(ladder, theme));
    let row = div()
        .id(SharedString::from(format!(
            "nodes-storage-{}",
            storage.name
        )))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .min_h(ladder.row_tall)
        .py(design::space::XS)
        .child(line)
        .child(design::row_caption(
            whereabouts(view, kept, storage),
            ladder,
            theme,
        ))
        .children(held);
    let row = design::pressed_row(row, ladder)
        .role(Role::Button)
        .aria_label(format!("Storage {}", storage.name))
        .focusable()
        .on_click(opens);
    let why = match doing {
        Doing::Stopped(why) => Some(told(why.clone(), theme.danger, ladder)),
        _ => None,
    };
    div().flex().flex_col().child(row).children(why)
}

fn held(stowage: &Stowage, listed: &Listed) -> (Amount, Amount) {
    let label = &listed.storage.label;
    (
        storages::has(stowage, label),
        storages::lacks(stowage, label),
    )
}

/// The storages whose vote other validators have still to give, for a reader who votes.
fn gathering(view: &Nodes, kept: &Kept, ladder: &Ladder, theme: &Theme) -> Vec<Div> {
    let Some(motions) = view.voting.motions.ready() else {
        return Vec::new();
    };
    let waiting = motions.waiting.iter().filter_map(|waiting| {
        let storage = storages::gathering(waiting.motion.as_ref()?)?;
        let id = SharedString::from(format!("nodes-storage-vote-{}", storage.name));
        let word = design::status(id, words::GATHERING, Tone::Warning, theme);
        let line = design::section_bar(
            design::row_title(storage.name.clone(), ladder, theme),
            word.text_type(ladder.secondary),
        );
        let votes = words::votes(waiting.voters.len(), motions.needed);
        Some(
            div()
                .flex()
                .flex_col()
                .child(line)
                .child(design::row_caption(
                    whereabouts(view, kept, &storage),
                    ladder,
                    theme,
                ))
                .child(design::quiet(votes, theme)),
        )
    });
    waiting.collect()
}

fn back(page: Page, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Option<AnyElement> {
    let press = clicked(cx, move |view, cx| {
        view.storage_page_shown(page.clone(), cx);
    });
    let back = || design::back_button("nodes-storage-back", words::STORAGE, press, ladder, theme);
    (!ladder.touch).then(back)
}

fn one(
    view: &Nodes,
    kept: &Kept,
    listed: &Listed,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let storage = &listed.storage;
    let stowed = view.stowed();
    let stowage = stowed.stowage.ready();
    let doing = kept.doing(listed, stowage);
    let word =
        state(&doing).map(|(word, tone)| design::status("nodes-storage-state", word, tone, theme));
    let title = design::section_bar(
        design::row_title(storage.name.clone(), ladder, theme),
        div().text_type(ladder.secondary).children(word),
    );
    let mut facts: Vec<(String, String)> = Vec::new();
    if let Some(stowage) = stowage {
        let (held, lacked) = held(stowage, listed);
        facts.push((words::HAS.into(), words::pieces(held.blobs, held.bytes)));
        if lacked.blobs > 0 {
            let lacked = words::pieces(lacked.blobs, lacked.bytes);
            facts.push((words::LACKS.into(), lacked));
        }
    }
    facts.push((words::KIND.into(), kept.kind(&storage.program).into()));
    facts.push((words::RUNS_ON.into(), node_words(view, &storage.node)));
    facts.extend(settings(listed));
    let why = match &doing {
        Doing::Stopped(why) => {
            let other = stowage.and_then(|stowage| kept.stands_in(&storage.name, stowage));
            let other = other.map(|other| other.storage.name.as_str());
            let free = view.storage().room();
            vec![
                told(why.clone(), theme.danger, ladder),
                design::quiet(words::stopped_meanwhile(free, other), theme),
            ]
        }
        _ => Vec::new(),
    };
    let facts = facts
        .into_iter()
        .map(|(label, value)| design::fact(label, value, ladder, theme));
    section
        .children(back(Page::List, ladder, theme, cx))
        .child(title)
        .children(facts)
        .children(why)
        .child(one_verbs(view, listed, &doing, ladder, theme, cx))
}

fn settings(listed: &Listed) -> Vec<(String, String)> {
    let (Some(form), Some(place)) = (&listed.form, &listed.place) else {
        return Vec::new();
    };
    let shown = form.asks().into_iter().filter_map(|field| {
        let (_, value) = place
            .settings
            .iter()
            .find(|(name, _)| *name == field.name)?;
        Some((field.title, value.clone()?))
    });
    shown.collect()
}

fn one_verbs(
    view: &Nodes,
    listed: &Listed,
    doing: &Doing,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let name = &listed.storage.name;
    let mut shown = Vec::new();
    let place = listed.place.as_ref();
    let mine = place.is_some_and(|place| Some(place.by) == view.storages.reader);
    let stopped = matches!(doing, Doing::Stopped(_));
    if mine {
        let changed = name.clone();
        let press = clicked(cx, move |view, cx| view.change_storage(changed.clone(), cx));
        let label = words::CHANGE_SETTINGS;
        let kind = if stopped {
            Kind::Primary
        } else {
            Kind::Outline
        };
        let change = button("nodes-storage-change", label, kind, press, ladder, theme);
        shown.push(change.into_any_element());
    }
    if mine && stopped {
        let tried = name.clone();
        let press = clicked(cx, move |view, cx| view.try_storage(tried.clone(), cx));
        let (id, label) = ("nodes-storage-try", words::TRY_AGAIN);
        let again = button(id, label, Kind::Outline, press, ladder, theme);
        shown.push(again.into_any_element());
    }
    if view.voting.votes() {
        let out = name.clone();
        let press = clicked(cx, move |view, cx| {
            view.storage_page_shown(Page::TakeOut(out.clone()), cx);
        });
        let (id, label) = ("nodes-storage-out", words::TAKE_OUT);
        let out = button(id, label, Kind::Outline, press, ladder, theme);
        shown.push(out.into_any_element());
    }
    verbs(shown)
}

struct Ask {
    label: &'static str,
    kind: Kind,
    asked: Vec<Asked>,
    back: Page,
}

fn asked(view: &Nodes, ask: Ask, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Div {
    let Ask {
        label,
        kind,
        asked,
        back,
    } = ask;
    let yes = clicked(cx, move |view, cx| {
        view.vote_from_storages(asked.clone(), cx)
    });
    let yes = button("nodes-storage-yes", label, kind, yes, ladder, theme)
        .enabled(view.voting.pressable());
    let no = clicked(cx, move |view, cx| {
        view.storage_page_shown(back.clone(), cx)
    });
    let other = match kind {
        Kind::Primary => Kind::Outline,
        _ => Kind::Primary,
    };
    let no = button("nodes-storage-no", words::CANCEL, other, no, ladder, theme);
    verbs([yes.into_any_element(), no.into_any_element()])
}

fn take_out(
    view: &Nodes,
    kept: &Kept,
    listed: &Listed,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let name = &listed.storage.name;
    let section = section.child(head(format!("{} {name}?", words::TAKE_OUT), ladder, theme));
    let stowed = view.stowed();
    let stowage = stowed.stowage.ready();
    let lost = stowage.map(|stowage| kept.alone(name, stowage));
    let stands_in = stowage.and_then(|stowage| kept.stands_in(name, stowage));
    let safe = lost.is_some_and(|lost| lost.blobs == 0) || stands_in.is_some();
    let mut others = kept.each.iter().map(|other| other.storage.name.as_str());
    let other = others.find(|other| *other != name.as_str());
    let section = match (safe, lost) {
        (true, _) => {
            let who = stands_in.map(|other| other.storage.name.as_str());
            section.child(design::quiet(words::taken_out_safe(who), theme))
        }
        (false, lost) => {
            let lost = lost.unwrap_or_default().bytes;
            let words = words::taken_out_lost(name, lost);
            section
                .child(told(words, theme.danger, ladder))
                .child(design::quiet(words::keep_them_open(other), theme))
        }
    };
    let left = kept.each.len().saturating_sub(1) as u32;
    let fewer = (left < kept.copies).then(|| words::fewer(left, kept.copies));
    let (label, kind) = match safe {
        true => (words::TAKE_OUT, Kind::Primary),
        false => (words::TAKE_OUT_ANYWAY, Kind::Outline),
    };
    let ask = Ask {
        label,
        kind,
        asked: kept.taken_out(name),
        back: Page::One(name.clone()),
    };
    section
        .children(fewer.map(|words| design::quiet(words, theme)))
        .child(design::quiet(words::STAYS_THERE, theme))
        .child(asked(view, ask, ladder, theme, cx))
}

fn bring_back(
    view: &Nodes,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let stowed = view.stowed();
    let gone = stowed.stowage.ready().map(|stowage| stowage.gone.bytes);
    let free = view.storage().room();
    let short = match (gone, free) {
        (Some(gone), Some(free)) if free < gone => {
            Some(told(words::not_enough(free), theme.danger, ladder))
        }
        _ => None,
    };
    let ask = Ask {
        label: words::BRING_BACK,
        kind: Kind::Outline,
        asked: vec![storages::copies(0)],
        back: Page::List,
    };
    section
        .child(head(words::BRING_BACK_ASKED, ladder, theme))
        .children(gone.map(|gone| design::quiet(words::fetches(gone), theme)))
        .child(design::quiet(words::OPENS_MEANWHILE, theme))
        .children(short)
        .child(asked(view, ask, ladder, theme, cx))
}
