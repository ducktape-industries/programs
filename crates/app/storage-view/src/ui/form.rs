//! The form that adds a storage or changes one, whatever fields its kind asks for, and the pickers.
use setting_view::ui::{self, On, group, quiet};
use view::design::{Kind, PickerChoice, PickerList};
use view::prelude::*;
use view::{Div, Stateful};

use super::{button, clicked, told, verbs};
use crate::adding::{ASKS, NAME, TRIES, field_id};
use crate::kept::Kept;
use crate::picking::Picked;
use crate::{Over, Storages, words};

pub(super) fn first_stop(view: &Storages) -> String {
    let first = || {
        let field = view.target()?.form.asks().into_iter().next()?;
        Some(field_id(&field.name))
    };
    let first = match view.open {
        Some(_) => first(),
        None => view.kind().map(|_| NAME.to_owned()),
    };
    first.unwrap_or_else(|| "setting-page-back".to_owned())
}

fn labelled(label: &'static str, control: impl IntoElement, on: On) -> Div {
    let label = div()
        .text_type(on.ladder.secondary)
        .text_color(on.theme.muted)
        .child(label);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(label)
        .child(control)
}

fn picker(
    view: &Storages,
    on: On,
    (picked, label): (Picked, &'static str),
    (shown, active): (String, usize),
    cx: &mut Context<Storages>,
) -> Div {
    let id = picked.id();
    let opening = cx.listener(move |view: &mut Storages, _: &(), _, cx| {
        view.toggles(picked, active, cx);
    });
    let open = move |window: &mut Window, app: &mut App| opening(&(), window, app);
    let picking = view.picker_of(picked);
    let control = design::picker(id, label, shown, on.ladder, on.theme, open);
    let control = control.open(picking.is_some());
    let waits = picking.is_some_and(|picking| picking.over.is_none());
    let placed = cx.listener(|view: &mut Storages, bounds: &Bounds<Pixels>, window, cx| {
        view.stands_over(*bounds, window, cx);
    });
    let anchor = SharedString::from(format!("{id}-anchor"));
    let anchor = sensor(anchor, div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(placed);
    let list = picker_list(view, on, (picked, label), cx);
    let held = design::picker_with(control, list).children(waits.then_some(anchor));
    labelled(label, held, on)
}

/// When validators delete a file: `chosen`, of at most `most` storages.
pub(super) fn copies(
    view: &Storages,
    on: On,
    chosen: u32,
    most: usize,
    cx: &mut Context<Storages>,
) -> Div {
    let shown = (words::once(chosen), (chosen as usize).min(most));
    let label = say!(when_validators_delete_file);
    picker(view, on, (Picked::Copies, label), shown, cx)
}

fn choice(
    picked: Picked,
    index: usize,
    label: String,
    is_chosen: bool,
    cx: &mut Context<Storages>,
) -> PickerChoice {
    let pick = cx.listener(move |view: &mut Storages, _: &(), window, cx| {
        let stood = view.stood();
        view.picks(picked, index, cx);
        view.keys_follow(&stood, window);
    });
    let id = SharedString::from(format!("{}-{index}", picked.id()));
    let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
    design::picker_choice(id, label, pressed).picked(is_chosen)
}

fn choices(view: &Storages, picked: Picked, cx: &mut Context<Storages>) -> Vec<PickerChoice> {
    let Some(kept) = view.kept.ready() else {
        return Vec::new();
    };
    match picked {
        Picked::Kind => {
            let chosen = view.kind();
            let kinds = kept.kinds.iter().enumerate().map(|(index, kind)| {
                let title = kind.form.title.clone();
                let choice = choice(picked, index, title, Some(kind) == chosen, cx);
                choice.caption(kind.form.note.clone())
            });
            kinds.collect()
        }
        Picked::Node => {
            let target = view.target();
            let chosen = target.as_ref().map(|target| target.node());
            let nodes = view.free().into_iter().enumerate().map(|(index, there)| {
                let key = there.key.as_slice();
                let label = view.node_words(key);
                choice(picked, index, label, Some(key) == chosen, cx)
            });
            nodes.collect()
        }
        Picked::Copies => {
            let listed = kept.each.len() as u32;
            let (chosen, most) = match view.over {
                Some(Over::Form) => (view.copies(), listed + 1),
                _ => (kept.copies, listed),
            };
            let numbers = (0..=most).map(|number| {
                let label = words::once(number);
                choice(picked, number as usize, label, number == chosen, cx)
            });
            numbers.collect()
        }
    }
}

fn picker_list(
    view: &Storages,
    on: On,
    (picked, label): (Picked, &'static str),
    cx: &mut Context<Storages>,
) -> Option<PickerList> {
    let picking = view.picker_of(picked)?;
    let over = picking.over?;
    let moved = cx.processor(|view: &mut Storages, index: usize, _, cx| view.moves_to(index, cx));
    let closing = cx.listener(|view: &mut Storages, _: &(), _, cx| view.stops_picking(cx));
    let (search, rows) = (&view.search, &view.choices);
    let list = design::picker_list(picked.id(), label, over, search, rows, on.ladder, on.theme)
        .placeholder(say!(search))
        .active(picking.active)
        .on_move(moved)
        .on_dismiss(move |window, app| closing(&(), window, app));
    let choices = choices(view, picked, cx).into_iter();
    Some(choices.fold(list, PickerList::choice))
}

pub(super) fn sections(
    view: &Storages,
    on: On,
    kept: &Kept,
    cx: &mut Context<Storages>,
) -> Vec<Div> {
    let adds = view.open.is_none();
    if adds & kept.kinds.is_empty() {
        let software = ui::opens_software(on, ("to-software", say!(open_software)), None);
        let none = quiet(say!(no_app_here_runs_storage), on);
        return vec![group().child(none).children(software)];
    }
    let mut parts: Vec<AnyElement> = Vec::new();
    if adds {
        parts.extend(whose(view, on, kept, cx));
    }
    parts.extend(fields(view, on));
    if adds {
        parts.extend(rule(view, on, kept, cx));
    } else {
        parts.extend(asks_its_owner(view, on));
    }
    let trying = [
        (TRIES, say!(node_is_trying_it_it)),
        (ASKS, say!(place_works_asking_for_approval)),
    ];
    let trying = trying
        .into_iter()
        .find(|(press, _)| on.setting.is_busy_with(press));
    let trying = trying.map(|(_, words)| design::under_way("storage-trying", words, on.theme));
    let comes = adds.then(|| quiet(ui::comes_of_it(on), on));
    let parts = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .children(parts);
    let filled = group()
        .child(parts)
        .children(comes)
        .children(ui::problems(on.setting, on.ladder, on.theme))
        .children(trying)
        .child(foot(view, on, cx));
    vec![filled]
}

/// What a new storage is called, its kind, and which computer of the reader's runs it.
fn whose(view: &Storages, on: On, kept: &Kept, cx: &mut Context<Storages>) -> Vec<AnyElement> {
    let input = Input::new(NAME, &view.draft.name, say!(name)).required(true);
    let name = design::field(input, on.ladder, on.theme)
        .label(say!(name))
        .when_some(view.draft.wrong_with(NAME), design::Field::problem);
    let mut parts = vec![name.into_any_element()];
    let Some(kind) = view.kind() else {
        return parts;
    };
    let at = kept.kinds.iter().position(|each| each == kind);
    let shown = (kind.form.title.clone(), at.unwrap_or_default());
    let note = Some(kind.form.note.clone()).filter(|note| !note.is_empty());
    let kinds = picker(view, on, (Picked::Kind, say!(kind)), shown, cx)
        .children(note.map(|note| design::row_caption(note, on.ladder, on.theme)));
    parts.push(kinds.into_any_element());
    if kind.waits {
        let app = design::program_called(&kind.program);
        let first = told(say!(network_has_yet_to_let_app, app), on.theme.warning, on);
        let opens = ("to-software", say!(open_software));
        let software = ui::opens_software(on, opens, Some(&kind.program));
        parts.push(group().child(first).children(software).into_any_element());
    }
    let Some(target) = view.target() else {
        let none = told(say!(none_of_your_nodes_can), on.theme.muted, on);
        parts.push(labelled(say!(runs_on), none, on).into_any_element());
        return parts;
    };
    let free = view.free();
    let at = free.iter().position(|there| there.key == target.node());
    let shown = (view.node_words(target.node()), at.unwrap_or_default());
    let nodes = picker(view, on, (Picked::Node, say!(runs_on)), shown, cx);
    parts.push(nodes.into_any_element());
    parts.extend(asks_its_owner(view, on));
    let validates = kept.own(target.node()).is_some_and(|own| own.validates);
    if kind.form.on_the_node & validates {
        parts.push(quiet(say!(this_one_takes_disk_of), on).into_any_element());
    }
    parts
}

/// What the press lets the storage's program do on the reader's computer, which their app asks them first.
fn asks_its_owner(view: &Storages, on: On) -> Option<AnyElement> {
    let target = view.target()?;
    let asks = design::powers(&target.placing()?.gives);
    let says = match asks.is_empty() {
        true => say!(it_runs_on_your_node).to_owned(),
        false => say!(running_it_there_lets_it, asks),
    };
    Some(quiet(says, on).into_any_element())
}

fn fields(view: &Storages, on: On) -> Vec<AnyElement> {
    let Some(target) = view.target() else {
        return Vec::new();
    };
    let fields = target.form.asks().into_iter().zip(&view.draft.fields);
    let shown = fields.map(|(field, typed)| {
        let id = SharedString::from(field_id(&field.name));
        let wrong = view.draft.wrong_with(&id);
        let is_kept = field.secret & target.before(&field.name).is_some();
        let input = Input::new(id, typed, field.title.clone())
            .secure(field.secret)
            .required(!is_kept);
        let hint = match is_kept {
            true => say!(stays_as_it_was_unless).to_owned(),
            false => field.hint,
        };
        let shown = design::field(input, on.ladder, on.theme)
            .label(field.title)
            .when_some(wrong, design::Field::problem);
        match hint.is_empty() {
            true => shown.into_any_element(),
            false => shown.caption(hint).into_any_element(),
        }
    });
    shown.collect()
}

/// When validators delete a file: whoever is asked for this chooses it here, and anybody else reads what it is, since they
/// would change it for the others unnoticed.
fn rule(view: &Storages, on: On, kept: &Kept, cx: &mut Context<Storages>) -> Vec<AnyElement> {
    if !kept.is_asked {
        let now = format!("{}.", words::rule(kept.copies));
        return vec![quiet(now, on).into_any_element()];
    }
    let (chosen, listed) = (view.copies(), kept.each.len());
    let mut parts = vec![copies(view, on, chosen, listed + 1, cx).into_any_element()];
    if (chosen, listed) == (1, 0) {
        parts.push(quiet(say!(with_one_storage_losing_it), on).into_any_element());
    }
    parts
}

fn foot(view: &Storages, on: On, cx: &mut Context<Storages>) -> Stateful<Div> {
    let adds = view.open.is_none();
    let label = if adds { say!(add_storage) } else { say!(save) };
    let waits = adds & view.kind().is_some_and(|kind| kind.waits);
    let press = clicked(cx, Storages::sends);
    let send = button(TRIES, label, Kind::Primary, press, on)
        .enabled(view.target().is_some() & !waits)
        .busy(on.setting.is_busy());
    let press = clicked(cx, Storages::closes);
    let cancel = button("storage-cancel", say!(cancel), Kind::Outline, press, on)
        .enabled(!on.setting.is_busy_with(ASKS));
    verbs([send.into_any_element(), cancel.into_any_element()]).id("storage-presses")
}
