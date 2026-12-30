//! The Storage block of the network's pane: where its files are, each storage with how it does, those
//! the network has yet to list, and the pages it opens: one storage, taking it out, and bringing every
//! file back to validators.
use abi::stowed::{Amount, Stowage};
use blobs_contract::storage::Storage;
use view::design::{Kind, Ladder, Tone};
use view::prelude::*;
use view::{Div, Memo, Stateful};
use vote_view::open::Vote;
use vote_view::ui::Shown;

use super::parts::{self, Elsewhere};
use crate::storages::{self, Doing, Kept, Listed, Page, Wanted};
use crate::stowed::Stowed;
use crate::voting::Asked;
use crate::words::{self, bytes};
use crate::{Nodes, tell};

mod form;

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn clicked(
    cx: &mut Context<Nodes>,
    does: impl Fn(&mut Nodes, &mut Context<Nodes>) + 'static,
) -> Click {
    Box::new(
        cx.listener(move |view: &mut Nodes, _: &ClickEvent, window, cx| {
            let left = view.storages.page.clone();
            does(view, cx);
            keys_follow(view, &left, window);
        }),
    )
}

pub(super) fn keys_follow(view: &mut Nodes, left: &Page, window: &mut Window) {
    let wrong = view.storages.draft.wrong.take();
    let is_left = view.storages.page != *left;
    let stop = wrong.or_else(|| is_left.then(|| stop(view, left)));
    let (false, Some(stop)) = (window.touch(), stop) else {
        return;
    };
    window.focus(stop);
    let asks = view.kept().and_then(|kept| question(view, kept));
    if let (true, Some(asks)) = (is_left, asks) {
        view.storages.results.say(asks.heard());
    }
}

fn stop(view: &Nodes, left: &Page) -> String {
    let stop = match (left, &view.storages.page) {
        (Page::One(name) | Page::TakeOut(name), Page::List) => {
            return format!("nodes-storage-{name}");
        }
        (_, Page::Form) => return form::first_stop(view),
        (Page::BringBack, Page::List) => "nodes-storage-copies",
        (_, Page::List) => "nodes-storage-add",
        (_, Page::TakeOut(_) | Page::BringBack) => "nodes-storage-no",
        (Page::Form, Page::One(_)) => "nodes-storage-change",
        (Page::TakeOut(_), Page::One(_)) => "nodes-storage-out",
        (_, Page::One(_)) => "nodes-storage-page-back",
    };
    stop.to_owned()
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

fn is_beside_the_list(cx: &App) -> bool {
    !design::one_page(super::list::WIDTH, cx)
}

fn head(id: &'static str, title: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    let title = design::row_title(title, ladder, theme);
    design::section_bar(parts::title(id, title), div())
}

pub(super) fn title(view: &Nodes, page: &Page) -> String {
    match page {
        Page::Form => match &view.storages.draft.changes {
            Some(name) => name.clone(),
            None => say!(add_storage).to_owned(),
        },
        Page::One(name) | Page::TakeOut(name) => name.clone(),
        Page::List | Page::BringBack => say!(storage).to_owned(),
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
    let section = design::section(theme).id("nodes-storages").child(head(
        "nodes-storages-title",
        say!(storage),
        ladder,
        theme,
    ));
    if view.reads_the_storages() {
        let id = "nodes-storages-loading";
        let kept = design::coming(id, say!(reading_where_files_are_kept), ladder, theme).inset();
        let kept = kept.rows(design::Lead::Nothing, design::placeholder::ROWS);
        return Some(section.child(kept.build()));
    }
    match &*view.storages.kept {
        Loadable::Ready(kept) | Loadable::Reloading(kept, _) => {
            let kept = kept.as_ref()?;
            Some(match kept.each.is_empty() {
                true => none_yet(view, kept, section, ladder, theme, cx),
                false => listed(view, kept, section, ladder, theme, cx),
            })
        }
        Loadable::Failed(refusal) => {
            let why = design::sentence(refusal);
            let retry = clicked(cx, |view, cx| view.read_storages(cx));
            Some(section.child(design::refused("nodes-storages", why, ladder, theme, retry)))
        }
        Loadable::Idle | Loadable::Loading(_) => None,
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
        .child(design::quiet(say!(this_network_has_none_every), theme))
        .child(design::quiet(say!(storage_keeps_contents_of_files), theme))
        .children(asking(view, kept, ladder, theme, cx));
    if let Some(why) = view.cannot_add() {
        return section.child(design::quiet(why, theme));
    }
    let safe = kept.readers.is_empty();
    let first = (!safe).then(|| words::update_first(&kept.readers));
    let software = (!safe).then(|| parts::opens(view, Elsewhere::Software, ladder, theme));
    section
        .children(first.map(|words| told(words, theme.warning, ladder)))
        .children(
            software
                .flatten()
                .map(|open| verbs([open.into_any_element()])),
        )
        .child(adds(
            (say!(add_storage), Kind::Primary, safe),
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
    let mut section = section.children(amounts(view, kept, &doing, ladder, theme, cx));
    for (listed, doing) in kept.each.iter().zip(&doing) {
        section = section.child(row(view, kept, listed, doing, ladder, theme, cx));
    }
    let moving = doing.contains(&Doing::Taking) || doing.contains(&Doing::Giving);
    let section = section
        .children(asking(view, kept, ladder, theme, cx))
        .children(moving.then(|| design::quiet(say!(everything_works_as_usual_meanwhile), theme)))
        .children(only_one(view, kept).map(|words| told(words, theme.warning, ladder)));
    let rule = match view.voting.votes() {
        true => form::copies(view, kept.copies, kept.each.len(), ladder, theme, cx),
        false => stated(kept.copies, theme),
    };
    let another = (say!(add_another), Kind::Outline, true);
    let adds = (view.cannot_add().is_none()).then(|| adds(another, ladder, theme, cx));
    section.child(rule).children(adds)
}

/// The rule for when validators delete a file, to a reader who does not vote on it.
fn stated(copies: u32, theme: &Theme) -> Div {
    design::quiet(format!("{}.", words::rule(copies)), theme)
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
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    let stowed = view.stowed();
    let Some(stowage) = stowed.stowage.ready() else {
        let unread = stowed.stowage.failed().map(|refusal| {
            let why = design::sentence(refusal);
            let retry = clicked(cx, |view, cx| tell(&view.stowed, cx, Stowed::read));
            design::refused("nodes-storages-amounts", why, ladder, theme, retry)
        });
        return unread
            .map(IntoElement::into_any_element)
            .into_iter()
            .collect();
    };
    let gives = doing.contains(&Doing::Giving);
    let (here, gone) = (stowage.here.bytes, stowage.gone.bytes);
    let shown = match (gives, kept.copies) {
        (true, _) => vec![
            ("back", say!(back_on_this_node), here, ""),
            (
                "gone",
                say!(only_in_storage),
                gone,
                say!(off_this_nodes_disk),
            ),
        ],
        (false, 0) => vec![("here", say!(on_this_node), here, "")],
        (false, _) => vec![
            ("gone", say!(in_storage), gone, say!(off_this_nodes_disk)),
            ("here", say!(not_moved_yet), here, say!(still_on_this_node)),
        ],
    };
    let figures = shown.iter().map(|&(of, label, amount, note)| {
        let id = SharedString::from(format!("nodes-storages-{of}"));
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
        let share = parts::share(shown[0].2, here + gone);
        let colour = theme.foreground;
        let bar = design::bar(
            "nodes-storages-moved",
            say!(files_moved_off_this_node),
            share,
            colour,
            theme,
        );
        parts.push(bar.into_any_element());
    }
    if !kept.counted() {
        parts.push(design::quiet(words::COUNTING, theme).into_any_element());
    }
    parts
}

fn state(doing: &Doing) -> Option<(&'static str, Tone)> {
    match doing {
        Doing::Stopped(_) => Some((say!(stopped), Tone::Danger)),
        Doing::Taking => Some((say!(taking_files), Tone::Warning)),
        Doing::Giving => Some((say!(giving_files_back), Tone::Warning)),
        Doing::Full => Some((say!(has_every_file), Tone::Good)),
        Doing::Unknown => None,
    }
}

/// What the list calls a computer too: this node, or one of the reader's by its name.
fn node_named(view: &Nodes, node: &[u8]) -> Option<String> {
    match view.stowed().is_told_by(node) {
        true => Some(say!(this_node_in_text).to_owned()),
        false => view.owned()?.told_by_name(node),
    }
}

fn node_words(view: &Nodes, node: &[u8]) -> String {
    let key = || say!(node_node, node = design::short_hex(&abi::hex(node)));
    node_named(view, node).unwrap_or_else(key)
}

fn node_heard(view: &Nodes, node: &[u8]) -> String {
    let key = || {
        let key = design::short_hex(&abi::hex(node));
        say!(node_by_key, key = design::spelled(&key))
    };
    node_named(view, node).unwrap_or_else(key)
}

fn whereabouts(kept: &Kept, storage: &Storage, node: String) -> String {
    let kind = kept.kind(&storage.program);
    say!(kind_run_by_node, kind, node)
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
    let state = state(doing);
    let word = state.map(|(word, tone)| {
        let id = SharedString::from(format!("nodes-storage-state-{}", storage.name));
        design::status(id, word, tone, theme).text_type(ladder.secondary)
    });
    let held = view.stowed().stowage.ready().map(|stowage| {
        let (held, lacked) = held(stowage, listed);
        words::has(held.bytes, lacked.bytes)
    });
    let why = match doing {
        Doing::Stopped(why) => Some(why.clone()),
        _ => None,
    };
    let run_by = node_heard(view, &storage.node);
    let says = [
        state.map(|(word, _)| word.to_owned()),
        why.clone(),
        Some(whereabouts(kept, storage, run_by)),
        held.clone(),
    ];
    let title = design::row_title(storage.name.clone(), ladder, theme);
    let named = div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(design::space::SM)
        .child(design::beside(div()).child(title))
        .children(word);
    let line = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::wraps(named, ladder))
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
            whereabouts(kept, storage, node_words(view, &storage.node)),
            ladder,
            theme,
        ))
        .children(held.map(|held| design::row_caption(held, ladder, theme)));
    let row = design::pressed_row(row, ladder)
        .role(Role::Button)
        .aria_label(say!(storage_name, name = storage.name))
        .aria_description(design::heard(says.into_iter().flatten()))
        .focusable()
        .on_click(opens);
    let why = why.map(|why| told(why, theme.danger, ladder));
    div().flex().flex_col().child(row).children(why)
}

fn held(stowage: &Stowage, listed: &Listed) -> (Amount, Amount) {
    let label = &listed.storage.label;
    (
        storages::has(stowage, label),
        storages::lacks(stowage, label),
    )
}

/// Each storage the network has yet to list, with how its vote stands or what the reader makes of its no.
fn asking(
    view: &Nodes,
    kept: &Kept,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Vec<AnyElement> {
    if let Some(refusal) = view.storages.asking.failed() {
        let why = say!(
            votes_cant_be_read_refusal,
            refusal = design::sentence(refusal)
        );
        let retry = clicked(cx, |view, cx| view.read_asking(cx));
        let why = design::refused("nodes-storages-asking", why, ladder, theme, retry);
        return vec![why.into_any_element()];
    }
    let wanted: Vec<&Wanted> = view.wanted().collect();
    let each = wanted.into_iter().map(|wanted| {
        let stands = match wanted.was_declined {
            true => declined(view, wanted, ladder, theme, cx),
            false => gathering(view, &wanted.vote, ladder, theme),
        };
        let named = asked_for(view, kept, wanted, ladder, theme);
        named.child(stands).into_any_element()
    });
    each.collect()
}

fn asked_for(view: &Nodes, kept: &Kept, wanted: &Wanted, ladder: &Ladder, theme: &Theme) -> Div {
    let storage = &wanted.storage;
    let id = SharedString::from(format!("nodes-storage-vote-{}", storage.name));
    let (word, tone) = match wanted.was_declined {
        true => (say!(declined), Tone::Danger),
        false => (say!(vote_gathering), Tone::Warning),
    };
    let word = design::status(id, word, tone, theme);
    let line = design::section_bar(
        design::row_title(storage.name.clone(), ladder, theme),
        word.text_type(ladder.secondary),
    );
    let shown = whereabouts(kept, storage, node_words(view, &storage.node));
    let shown = design::row_caption(shown, ladder, theme);
    let id = SharedString::from(format!("nodes-storage-vote-on-{}", storage.name));
    let read = whereabouts(kept, storage, node_heard(view, &storage.node));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(line)
        .child(design::read_as(shown.id(id), read))
}

fn gathering(view: &Nodes, vote: &Vote, ladder: &Ladder, theme: &Theme) -> Div {
    let shown = Shown {
        chain: view.chain.as_deref().unwrap_or_default(),
        reader: view.storages.reader,
        ladder,
        theme,
    };
    let page = ducklink::mint(shown.chain, valset_contract::PROGRAM, &["vote", &vote.id]);
    let asking = view.storages.asking.ready();
    let needed = asking.map_or(0, |asking| asking.needed);
    vote_view::ui::stands(vote, needed, page, shown)
}

/// What the reader who asked for it makes of the no: its place stands until they give it up.
fn declined(
    view: &Nodes,
    wanted: &Wanted,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let name = &wanted.storage.name;
    let request = wanted.vote.request.as_ref();
    let who = request.map_or(&[][..], |request| request.declined.as_slice());
    let who = vote_view::voters::named(who, view.storages.reader);
    let answers = view.storages.answering.is_none();
    let (says, again) = match view.has_storage_named(name) {
        true => (say!(declined_storage_lost_its_name, name), None),
        false => {
            let storage = wanted.storage.clone();
            let press = clicked(cx, move |view, cx| view.ask_again(storage.clone(), cx));
            let id = SharedString::from(format!("nodes-storage-ask-again-{name}"));
            let again = button(id, say!(ask_again), Kind::Primary, press, ladder, theme);
            (say!(who_declined_storage, who), Some(again))
        }
    };
    let storage = wanted.storage.clone();
    let press = clicked(cx, move |view, cx| view.give_up(&storage, cx));
    let id = SharedString::from(format!("nodes-storage-give-up-{name}"));
    let give_up = button(id, say!(dont_add_it), Kind::Outline, press, ladder, theme);
    div()
        .flex()
        .flex_col()
        .child(design::quiet(says, theme))
        .child(verbs(
            again
                .into_iter()
                .chain([give_up])
                .map(|verb| verb.enabled(answers).into_any_element()),
        ))
}

fn back(page: Page, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Option<AnyElement> {
    let press = clicked(cx, move |view, cx| {
        view.storage_page_shown(page.clone(), cx);
    });
    let back = || design::back_button("nodes-storage-page", say!(storage), press, ladder, theme);
    is_beside_the_list(cx).then(back)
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
    let word = div().text_type(ladder.secondary).children(word);
    let title = match is_beside_the_list(cx) {
        true => {
            let title = design::row_title(storage.name.clone(), ladder, theme);
            design::section_bar(parts::title("nodes-storage-title", title), word)
        }
        false => word,
    };
    let fact = |label: String, value: String| design::fact(label, value, ladder, theme);
    let mut facts = Vec::new();
    if let Some(stowage) = stowage {
        let (held, lacked) = held(stowage, listed);
        let held = words::pieces(held.blobs, held.bytes);
        facts.push(fact(say!(has).into(), held));
        if lacked.blobs > 0 {
            let lacked = words::pieces(lacked.blobs, lacked.bytes);
            facts.push(fact(say!(lacks).into(), lacked));
        }
    }
    let runs_on = div()
        .id("nodes-storage-runs-on")
        .child(node_words(view, &storage.node));
    let runs_on = design::read_as(runs_on, node_heard(view, &storage.node));
    let kind = kept.kind(&storage.program).to_owned();
    facts.push(fact(say!(kind).into(), kind));
    facts.push(design::fact(say!(runs_on), runs_on, ladder, theme));
    let set = settings(listed).into_iter().enumerate();
    facts.extend(set.map(|(index, (label, value))| {
        let id = format!("nodes-storage-setting-{index}");
        let value = design::value_to_copy(id, label.clone(), value, ladder, theme).copies(
            &view.answers,
            |view| &mut view.answers,
            cx,
        );
        design::fact(label, value, ladder, theme)
    }));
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
        let label = say!(change_settings);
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
        let (id, label) = ("nodes-storage-try", say!(try_again));
        let again = button(id, label, Kind::Outline, press, ladder, theme);
        shown.push(again.into_any_element());
    }
    if view.voting.votes() {
        let out = name.clone();
        let press = clicked(cx, move |view, cx| {
            view.storage_page_shown(Page::TakeOut(out.clone()), cx);
        });
        let (id, label) = ("nodes-storage-out", say!(take_out));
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

/// What a page asks before it votes, as it is drawn and as it is said once the page opens. Its
/// amounts move with every block, so the drawn words are never live.
struct Question {
    title: String,
    lines: Vec<(String, bool)>,
    is_safe: bool,
}

impl Question {
    fn heard(&self) -> String {
        let lines = self.lines.iter().map(|(line, _)| line.as_str());
        let lines: Vec<&str> = [self.title.as_str()].into_iter().chain(lines).collect();
        lines.join(" ")
    }

    fn drawn(self, section: Stateful<Div>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
        let lines = self.lines.into_iter().map(|(line, warns)| match warns {
            true => told(line, theme.danger, ladder),
            false => design::quiet(line, theme),
        });
        section
            .child(head("nodes-storage-title", self.title, ladder, theme))
            .children(lines)
    }
}

fn question(view: &Nodes, kept: &Kept) -> Option<Question> {
    match &view.storages.page {
        Page::TakeOut(name) => Some(asks_to_take_out(view, kept, name)),
        Page::BringBack => Some(asks_to_bring_back(view)),
        Page::List | Page::Form | Page::One(_) => None,
    }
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
    let no = button("nodes-storage-no", say!(cancel), other, no, ladder, theme);
    verbs([yes.into_any_element(), no.into_any_element()])
}

fn asks_to_take_out(view: &Nodes, kept: &Kept, name: &str) -> Question {
    let stowed = view.stowed();
    let stowage = stowed.stowage.ready();
    let lost = stowage.map(|stowage| kept.alone(name, stowage));
    let stands_in = stowage.and_then(|stowage| kept.stands_in(name, stowage));
    let is_safe = lost.is_some_and(|lost| lost.blobs == 0) || stands_in.is_some();
    let mut others = kept.each.iter().map(|other| other.storage.name.as_str());
    let other = others.find(|other| *other != name);
    let mut lines = match is_safe {
        true => {
            let who = stands_in.map(|other| other.storage.name.as_str());
            vec![(words::taken_out_safe(who), false)]
        }
        false => {
            let lost = lost.unwrap_or_default().bytes;
            vec![
                (words::taken_out_lost(name, lost), true),
                (words::keep_them_open(other), false),
            ]
        }
    };
    let left = kept.each.len().saturating_sub(1) as u32;
    let is_fewer = left < kept.copies;
    lines.extend(is_fewer.then(|| (words::fewer(left, kept.copies), false)));
    lines.push((say!(what_it_has_stays_there).to_owned(), false));
    Question {
        title: say!(take_out_name, name),
        lines,
        is_safe,
    }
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
    let asks = asks_to_take_out(view, kept, name);
    let (label, kind) = match asks.is_safe {
        true => (say!(take_out), Kind::Primary),
        false => (say!(take_out_anyway), Kind::Outline),
    };
    let ask = Ask {
        label,
        kind,
        asked: kept.taken_out(name),
        back: Page::One(name.clone()),
    };
    asks.drawn(section, ladder, theme)
        .child(asked(view, ask, ladder, theme, cx))
}

fn asks_to_bring_back(view: &Nodes) -> Question {
    let stowed = view.stowed();
    let gone = stowed.stowage.ready().map(|stowage| stowage.gone.bytes);
    let short = match (gone, view.storage().room()) {
        (Some(gone), Some(free)) if free < gone => Some((words::not_enough(free), true)),
        _ => None,
    };
    let is_safe = short.is_none();
    let fetched = gone.map(|gone| (words::fetches(gone), false));
    let meanwhile = Some((say!(files_open_as_usual_meanwhile).to_owned(), false));
    Question {
        title: say!(keep_every_file_on_validators).to_owned(),
        lines: [fetched, meanwhile, short].into_iter().flatten().collect(),
        is_safe,
    }
}

fn bring_back(
    view: &Nodes,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let ask = Ask {
        label: say!(bring_back),
        kind: Kind::Outline,
        asked: vec![storages::copies(0)],
        back: Page::List,
    };
    asks_to_bring_back(view)
        .drawn(section, ladder, theme)
        .child(asked(view, ask, ladder, theme, cx))
}
