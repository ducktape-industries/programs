//! The screen: where the files are, each storage with how it does and those the network has yet to list, and the pages it
//! opens in their place.
mod form;
mod pages;

use abi::stowed::{Amount, Stowage};
use blobs_contract::Op;
use blobs_contract::storage::Storage;
use setting_view::Keeps;
use setting_view::ui::{self, On, group, quiet};
use view::design::{Kind, Ladder, Nav, Tone, bytes};
use view::prelude::*;
use view::{BackEvent, Div};
use vote_view::open::Vote;

use crate::kept::{Doing, Kept, Listed, Wanted, does, has, lacks};
use crate::{Over, Storages, words};

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Which page is shown, and what lies over it.
type Stood = (Option<String>, Option<Over>);

/// A press, after which the keys stand where the page it led to begins.
fn clicked(
    cx: &mut Context<Storages>,
    does: impl Fn(&mut Storages, &mut Context<Storages>) + 'static,
) -> Click {
    Box::new(
        cx.listener(move |view: &mut Storages, _: &ClickEvent, window, cx| {
            let stood = view.stood();
            does(view, cx);
            view.keys_follow(&stood, window);
        }),
    )
}

impl Storages {
    fn stood(&self) -> Stood {
        (self.open.clone(), self.over)
    }

    fn keys_follow(&mut self, stood: &Stood, window: &mut Window) {
        let has_moved = self.stood() != *stood;
        let wrong = self.draft.wrong.as_ref().map(|wrong| wrong.field.clone());
        let stop = wrong.or_else(|| has_moved.then(|| self.stop(stood)));
        let (false, Some(stop)) = (window.touch(), stop) else {
            return;
        };
        window.focus(stop);
        let asks = pages::question(self).filter(|_| has_moved);
        if let Some(asks) = asks {
            self.setting.results.say(asks.heard());
        }
    }

    /// Where the keys stand on the page that is shown now, by the one that was left.
    fn stop(&self, (open, over): &Stood) -> String {
        let is_open = self.open.is_some();
        match (self.over, over) {
            (Some(Over::Form), _) => form::first_stop(self),
            (None, Some(Over::Copies(_))) => "storage-copies".into(),
            (None, Some(Over::Form)) if is_open => "storage-change".into(),
            (None, Some(Over::Form)) => "storage-add".into(),
            (None, Some(Over::TakeOut)) if is_open => "storage-out".into(),
            _ => match open {
                Some(name) if !is_open => format!("storage-row-{name}"),
                _ => "setting-page-back".into(),
            },
        }
    }

    /// Why the reader can't add a storage: it runs on a computer of theirs, once whoever approves changes here agrees.
    fn cannot_add(&self, kept: &Kept) -> Option<Words> {
        if self.setting.reader.account.is_none() {
            return Some(vote_view::ui::NEEDS_AN_ACCOUNT);
        }
        if kept.mine.is_empty() {
            return Some(crate::sentences::storage_runs_on_your_computer);
        }
        (!kept.asks_somebody).then_some(crate::sentences::storage_is_added_by_validators)
    }

    /// Whether the reader can have a change of what is listed asked for.
    fn may_ask(&self, kept: &Kept) -> bool {
        self.setting.reader.account.is_some() & kept.asks_somebody
    }

    /// The connected node by its word, or one of the reader's computers by its name.
    fn called(&self, node: &[u8]) -> Option<String> {
        let own = self.kept.ready().and_then(|kept| kept.own(node));
        let is_here = self.here.ready().is_some_and(|here| {
            let is_beside = own.is_some_and(|own| own.is(&here.node));
            is_beside | (here.node == node)
        });
        match is_here {
            true => Some(say!(this_node_in_text).to_owned()),
            false => own?.name.clone(),
        }
    }

    fn node_words(&self, node: &[u8]) -> String {
        let key = || say!(node_node, node = design::short_hex(&abi::hex(node)));
        self.called(node).unwrap_or_else(key)
    }

    fn node_heard(&self, node: &[u8]) -> String {
        let key = || {
            let key = design::short_hex(&abi::hex(node));
            say!(node_by_key, key = design::spelled(&key))
        };
        self.called(node).unwrap_or_else(key)
    }
}

fn button(
    id: impl Into<ElementId>,
    label: &'static str,
    kind: Kind,
    press: Click,
    on: On,
) -> design::Button<Click> {
    design::button(id, label, on.ladder, on.theme, press).kind(kind)
}

fn verbs(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .pt(design::space::XS)
        .children(buttons)
}

fn told(words: impl Into<SharedString>, tone: Hsla, on: On) -> Div {
    div()
        .text_type(on.ladder.secondary)
        .text_color(tone)
        .child(words.into())
}

fn sections(
    view: &Storages,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Storages>,
) -> Vec<Div> {
    let on = match ui::on(view, ladder, theme, cx) {
        Ok(on) => on,
        Err(waits) => return vec![waits],
    };
    let kept = match ui::read(&view.kept, Storages::read, ladder, theme, cx) {
        Ok(kept) => kept,
        Err(waits) => return vec![waits],
    };
    if view.depth() > 0 {
        return pages::sections(view, on, kept, cx);
    }
    match kept.each.is_empty() {
        true => none_yet(view, on, kept, cx),
        false => listed(view, on, kept, cx),
    }
}

fn none_yet(view: &Storages, on: On, kept: &Kept, cx: &mut Context<Storages>) -> Vec<Div> {
    let mut sections = vec![
        group()
            .child(quiet(say!(this_network_has_none_every), on))
            .child(quiet(say!(storage_keeps_contents_of_files), on)),
    ];
    sections.extend(waiting(view, on, kept, cx));
    let add = match view.cannot_add(kept) {
        Some(why) => group().child(quiet(why, on)),
        None => {
            let is_safe = kept.readers.is_empty();
            let first = (!is_safe).then(|| words::update_first(&kept.readers));
            let opens = ("to-software", say!(open_software));
            let software = ui::opens_software(on, opens, None).filter(|_| !is_safe);
            group()
                .children(first.map(|words| told(words, on.theme.warning, on)))
                .children(software)
                .child(adds((say!(add_storage), Kind::Primary, is_safe), on, cx))
        }
    };
    sections.push(add);
    sections
}

fn adds(
    (label, kind, enabled): (&'static str, Kind, bool),
    on: On,
    cx: &mut Context<Storages>,
) -> Div {
    let press = clicked(cx, Storages::opens_the_form);
    let add = button("storage-add", label, kind, press, on).enabled(enabled);
    verbs([add.into_any_element()])
}

fn listed(view: &Storages, on: On, kept: &Kept, cx: &mut Context<Storages>) -> Vec<Div> {
    let stowage = view.here.ready().map(|here| &here.stowage);
    let each = kept.each.iter();
    let doing: Vec<Doing> = each.map(|listed| kept.doing(listed, stowage)).collect();
    let moves = doing.contains(&Doing::Taking) | doing.contains(&Doing::Giving);
    let rows = kept.each.iter().zip(&doing);
    let rows = rows.map(|(listed, doing)| row(view, kept, listed, doing, on, cx));
    let rows = group()
        .children(rows)
        .children(moves.then(|| quiet(say!(everything_works_as_usual_meanwhile), on)))
        .children(only_one(kept, stowage).map(|words| told(words, on.theme.warning, on)));
    let mut sections: Vec<Div> = amounts(view, kept, &doing, on, cx).into_iter().collect();
    sections.push(rows);
    sections.extend(waiting(view, on, kept, cx));
    sections.push(match view.may_ask(kept) {
        true => form::copies(view, on, kept.copies, kept.each.len(), cx),
        false => quiet(format!("{}.", words::rule(kept.copies)), on),
    });
    let another = (say!(add_another), Kind::Outline, true);
    let another = view
        .cannot_add(kept)
        .is_none()
        .then(|| adds(another, on, cx));
    sections.extend(another);
    sections
}

fn only_one(kept: &Kept, stowage: Option<&Stowage>) -> Option<String> {
    let [only] = kept.each.as_slice() else {
        return None;
    };
    let gone = stowage?.gone.blobs;
    (gone > 0).then(|| say!(only_name_has_these_files, name = only.storage.name))
}

/// How much is where by the connected node, and how far it has come where files move.
fn amounts(
    view: &Storages,
    kept: &Kept,
    doing: &[Doing],
    on: On,
    cx: &mut Context<Storages>,
) -> Option<Div> {
    let Some(here) = view.here.ready() else {
        let why = design::sentence(view.here.failed()?);
        let retry = clicked(cx, Storages::tries_here_again);
        let why = design::refused("storage-amounts", why, on.ladder, on.theme, retry);
        return Some(div().child(why.px_0()));
    };
    let gives = doing.contains(&Doing::Giving);
    let (stays, gone) = (here.stowage.here.bytes, here.stowage.gone.bytes);
    let shown = match (gives, kept.copies) {
        (true, _) => vec![
            ("back", say!(back_on_this_node), stays, ""),
            (
                "gone",
                say!(only_in_storage),
                gone,
                say!(off_this_nodes_disk),
            ),
        ],
        (false, 0) => vec![("here", say!(on_this_node), stays, "")],
        (false, _) => vec![
            ("gone", say!(in_storage), gone, say!(off_this_nodes_disk)),
            ("here", say!(not_moved_yet), stays, say!(still_on_this_node)),
        ],
    };
    let figures = shown.iter().map(|&(of, label, amount, note)| {
        let id = SharedString::from(format!("storage-amount-{of}"));
        let figure = design::figure(id, label, bytes(amount), on.ladder, on.theme);
        match note.is_empty() | (amount == 0) {
            true => figure.into_any_element(),
            false => figure.note(note).into_any_element(),
        }
    });
    let figures = design::figures(figures.collect(), on.ladder);
    let is_moving = match (gives, kept.copies) {
        (true, _) => gone > 0,
        (false, 0) => false,
        (false, _) => stays > 0,
    };
    let is_stopped = doing.iter().any(Doing::is_stopped);
    let bar = (is_moving & !is_stopped).then(|| {
        let share = shown[0].2 as f32 / (stays + gone) as f32;
        let says = say!(files_moved_off_this_node);
        design::bar("storage-moved", says, share, on.theme.foreground, on.theme)
    });
    let counting = (!kept.counted()).then(|| quiet(words::COUNTING, on));
    Some(group().child(figures).children(bar).children(counting))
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

fn whereabouts(kept: &Kept, storage: &Storage, node: String) -> String {
    let kind = kept.title(&storage.program);
    say!(kind_run_by_node, kind, node)
}

/// How much `listed` has of the files, and how much it lacks.
fn held(stowage: &Stowage, listed: &Listed) -> (Amount, Amount) {
    let label = &listed.storage.label;
    (has(stowage, label), lacks(stowage, label))
}

fn row(
    view: &Storages,
    kept: &Kept,
    listed: &Listed,
    doing: &Doing,
    on: On,
    cx: &mut Context<Storages>,
) -> Div {
    let On { ladder, theme, .. } = on;
    let storage = &listed.storage;
    let name = storage.name.clone();
    let opens = clicked(cx, move |view, cx| view.goes(Some(name.clone()), cx));
    let state = state(doing);
    let word = state.map(|(word, tone)| {
        let id = SharedString::from(format!("storage-state-{}", storage.name));
        design::status(id, word, tone, theme).text_type(ladder.secondary)
    });
    let held = view.here.ready().map(|here| {
        let (held, lacked) = held(&here.stowage, listed);
        words::has(held.bytes, lacked.bytes)
    });
    let why = match doing {
        Doing::Stopped(why) => Some(why.clone()),
        _ => None,
    };
    let run_by = view.node_heard(&storage.node);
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
    let run_by = whereabouts(kept, storage, view.node_words(&storage.node));
    let row = div()
        .id(SharedString::from(format!("storage-row-{}", storage.name)))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .min_h(ladder.row_tall)
        .py(design::space::XS)
        .child(line)
        .child(design::row_caption(run_by, ladder, theme))
        .children(held.map(|held| design::row_caption(held, ladder, theme)));
    let row = design::pressed_row(row, ladder)
        .role(Role::Button)
        .aria_label(say!(storage_name, name = storage.name))
        .aria_description(design::heard(says.into_iter().flatten()))
        .focusable()
        .on_click(opens);
    let why = why.map(|why| told(why, theme.danger, on));
    div().flex().flex_col().child(row).children(why)
}

/// What the network has yet to agree to, and what runs for no storage.
fn waiting(view: &Storages, on: On, kept: &Kept, cx: &mut Context<Storages>) -> Vec<Div> {
    let wanted = kept.wanted(on.open, on.setting.reader.account);
    let wanted = wanted.into_iter().map(|wanted| {
        let stands = match wanted.was_declined {
            true => declined(view, on, kept, &wanted, cx),
            false => ui::stands(on, wanted.vote),
        };
        asked_for(view, on, kept, &wanted).child(stands)
    });
    let wanted: Vec<Div> = wanted.collect();
    let changes = on.open.votes.iter();
    let changes = changes.filter_map(|vote| Some(ui::vote(on, changes_what(vote)?, vote)));
    let idle = kept.kinds.iter().filter_map(|kind| {
        let idle = kind.idle();
        let on_these = idle.iter().map(|there| view.node_words(&there.key));
        let computers = design::listed(&on_these.collect::<Vec<_>>());
        let app = design::program_called(&kind.program);
        let says = quiet(say!(app_runs_and_keeps_nothing, app, computers), on);
        let page = computers_view::runs_at(&kind.program);
        let link = view.nodes.mint(&on.setting.chain, &page)?;
        let id = SharedString::from(format!("storage-idle-{}", kind.program));
        let open = design::open_button(id, say!(open_nodes), link, on.ladder, on.theme);
        let open = div().flex().child(open.kind(Kind::Outline));
        (!idle.is_empty()).then(|| group().child(says).child(open))
    });
    wanted.into_iter().chain(changes).chain(idle).collect()
}

/// What an open vote changes of where files are kept, none where it lists a storage, which is shown as that.
fn changes_what(vote: &Vote) -> Option<String> {
    let mut says = Vec::new();
    for op in does(vote) {
        match op {
            Op::List { .. } => return None,
            Op::Unlist { name } => says.push(say!(take_storage_name_off_list, name)),
            Op::Copies { copies } => says.push(words::rule(copies)),
            _ => {}
        }
    }
    (!says.is_empty()).then(|| says.join(". "))
}

fn asked_for(view: &Storages, on: On, kept: &Kept, wanted: &Wanted) -> Div {
    let storage = &wanted.storage;
    let id = SharedString::from(format!("storage-asked-{}", storage.name));
    let (word, tone) = match wanted.was_declined {
        true => (say!(declined), Tone::Danger),
        false => (say!(vote_gathering), Tone::Warning),
    };
    let word = design::status(id, word, tone, on.theme).text_type(on.ladder.secondary);
    let title = design::row_title(storage.name.clone(), on.ladder, on.theme);
    let shown = whereabouts(kept, storage, view.node_words(&storage.node));
    let shown = design::row_caption(shown, on.ladder, on.theme);
    let id = SharedString::from(format!("storage-asked-on-{}", storage.name));
    let read = whereabouts(kept, storage, view.node_heard(&storage.node));
    group()
        .child(design::section_bar(title, word))
        .child(design::read_as(shown.id(id), read))
}

/// What the reader who asked for it makes of the no: its place stands until they give it up.
fn declined(
    view: &Storages,
    on: On,
    kept: &Kept,
    wanted: &Wanted,
    cx: &mut Context<Storages>,
) -> Div {
    let name = &wanted.storage.name;
    let request = wanted.vote.request.as_ref();
    let who = request.map_or(&[][..], |request| request.declined.as_slice());
    let who = vote_view::voters::named(who, on.setting.reader.account);
    let motion = wanted.vote.read();
    let motion = motion.filter(|_| !kept.has_a_storage_named(name, on.open));
    let says = match motion.is_some() {
        true => say!(who_declined_storage, who),
        false => say!(declined_storage_lost_its_name, name),
    };
    let again = motion.map(|motion| {
        let asked = (motion, view.note_again(wanted));
        let press = (format!("storage-ask-again-{name}"), say!(ask_again));
        ui::press(on, press, asked, say!(add_storage_name, name), cx)
    });
    let id = format!("storage-give-up-{name}");
    let (press, storage) = (id.clone(), wanted.storage.clone());
    let pressed = clicked(cx, move |view, cx| view.gives_up(&press, &storage, cx));
    let give_up = button(
        SharedString::from(id.clone()),
        say!(dont_add_it),
        Kind::Outline,
        pressed,
        on,
    );
    let give_up = give_up
        .enabled(!on.setting.is_busy())
        .busy(on.setting.is_busy_with(&id));
    group()
        .child(quiet(says, on))
        .child(verbs(again.into_iter().chain([give_up.into_any_element()])))
}

fn nav(view: &Storages, cx: &mut Context<Storages>) -> Nav {
    let back = clicked(cx, Storages::back);
    match view.visits.landed_on(1) & view.over.is_none() {
        true => {
            let list = clicked(cx, Storages::shows_the_list);
            Nav::landed(1, back, say!(storage), list)
        }
        false => Nav::back(view.depth(), back),
    }
}

impl Render for Storages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let sections = sections(self, &ladder, &theme, cx);
        let shown = match pages::title(self) {
            None => ui::screen(self, say!(storage), sections, &ladder, &theme, cx),
            Some(title) => {
                let nav = nav(self, cx);
                let page = ui::page(self, title, nav, sections, &ladder, &theme, cx);
                page.into_any_element()
            }
        };
        let back = cx.listener(|view: &mut Self, _: &BackEvent, _, cx| view.back(cx));
        div()
            .id("storages")
            .size_full()
            .flex()
            .flex_col()
            .when(self.pops(), |root| root.on_back(back))
            .child(shown)
    }
}
