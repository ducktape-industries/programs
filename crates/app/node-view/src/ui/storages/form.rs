//! The form that adds a storage or changes one, whatever fields its kind asks for, and the pickers
//! of the Storage block.
use view::design::{Kind, Ladder, PickerChoice, PickerList};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{self, Elsewhere};
use super::{Click, clicked, keys_follow, node_words, told};
use crate::storages::{Page, Picked, field_id};
use crate::{Nodes, words};

pub(super) fn first_stop(view: &Nodes) -> String {
    let draft = &view.storages.draft;
    let fields = view.draft_target().map(|target| target.form.asks());
    let field = fields.and_then(|fields| fields.into_iter().next());
    let stop = match (draft.busy(), &draft.changes, field) {
        (true, ..) => "nodes-storage-send",
        (false, None, _) if !view.kinds().is_empty() => "nodes-storage-name",
        (false, Some(_), Some(field)) => return field_id(&field.name),
        _ => "nodes-storage-cancel",
    };
    stop.to_owned()
}

fn labelled(label: &'static str, control: impl IntoElement, ladder: &Ladder, theme: &Theme) -> Div {
    let label = div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(label);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(label)
        .child(control)
}

fn picker(
    view: &Nodes,
    picked: Picked,
    label: &'static str,
    (shown, active): (String, usize),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let id = picked.id();
    let opening = cx.listener(move |view: &mut Nodes, _: &(), _, cx| {
        view.toggle_picker(picked, active, cx);
    });
    let open = move |window: &mut Window, app: &mut App| opening(&(), window, app);
    let picking = view.storages.picking.as_ref();
    let picking = picking.filter(|picking| picking.picked == picked);
    let control = design::picker(id, label, shown, ladder, theme, open).open(picking.is_some());
    let waits = picking.is_some_and(|picking| picking.over.is_none());
    let placed = cx.listener(|view: &mut Nodes, bounds: &Bounds<Pixels>, window, cx| {
        view.place_picker(*bounds, window, cx);
    });
    let anchor = sensor(
        SharedString::from(format!("{id}-anchor")),
        div().size_full(),
    )
    .absolute()
    .inset_0()
    .on_bounds(placed);
    let list = picker_list(view, picked, label, ladder, theme, cx);
    let held = design::picker_with(control, list).children(waits.then_some(anchor));
    labelled(label, held, ladder, theme)
}

pub(super) fn copies(
    view: &Nodes,
    chosen: u32,
    most: usize,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Div {
    let shown = (words::once(chosen), (chosen as usize).min(most));
    picker(
        view,
        Picked::Copies,
        say!(when_validators_delete_file),
        shown,
        ladder,
        theme,
        cx,
    )
}

fn choice(
    picked: Picked,
    index: usize,
    label: String,
    chosen: bool,
    cx: &mut Context<Nodes>,
) -> PickerChoice {
    let pick = cx.listener(move |view: &mut Nodes, _: &(), window, cx| {
        let left = view.storages.page.clone();
        view.pick_choice(picked, index, cx);
        if view.storages.page != left {
            keys_follow(view, &left, window);
        } else if !view.voting.confirming.is_empty() {
            view.keys_to_the_question(picked.id(), window);
        }
    });
    let id = SharedString::from(format!("{}-{index}", picked.id()));
    let pressed = move |window: &mut Window, app: &mut App| pick(&(), window, app);
    design::picker_choice(id, label, pressed).picked(chosen)
}

fn choices(view: &Nodes, picked: Picked, cx: &mut Context<Nodes>) -> Vec<PickerChoice> {
    match picked {
        Picked::Kind => {
            let chosen = view.draft_offered().map(|kind| &kind.program);
            let kinds = view.kinds().iter().enumerate();
            let kinds = kinds.map(|(index, kind)| {
                let title = kind.form.title.clone();
                let chosen = Some(&kind.program) == chosen;
                choice(picked, index, title, chosen, cx).caption(kind.form.note.clone())
            });
            kinds.collect()
        }
        Picked::Node => {
            let chosen = view.draft_own().map(|own| &own.node.key);
            let nodes = view.free_nodes().into_iter().enumerate();
            let nodes = nodes.map(|(index, own)| {
                let key = &own.node.key;
                choice(
                    picked,
                    index,
                    node_words(view, key),
                    Some(key) == chosen,
                    cx,
                )
            });
            nodes.collect()
        }
        Picked::Copies => {
            let listed = view.kept().map_or(0, |kept| kept.each.len());
            let (chosen, most) = match view.storages.page {
                Page::Form => (view.draft_copies(), listed + 1),
                _ => (view.kept().map_or(0, |kept| kept.copies), listed),
            };
            let numbers = 0..=most as u32;
            let numbers = numbers.map(|number| {
                let label = words::once(number);
                choice(picked, number as usize, label, number == chosen, cx)
            });
            numbers.collect()
        }
    }
}

fn picker_list(
    view: &Nodes,
    picked: Picked,
    label: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Option<PickerList> {
    let picking = view.storages.picking.as_ref();
    let picking = picking.filter(|picking| picking.picked == picked)?;
    let over = picking.over?;
    let moved = cx.processor(|view: &mut Nodes, index: usize, _, cx| {
        view.move_in_picker(index, cx);
    });
    let closing = cx.listener(|view: &mut Nodes, _: &(), _, cx| view.close_picker(cx));
    let (search, rows) = (&view.storages.search, &view.storages.choices);
    let list = design::picker_list(picked.id(), label, over, search, rows, ladder, theme)
        .placeholder(say!(search))
        .active(picking.active)
        .on_move(moved)
        .on_dismiss(move |window, app| closing(&(), window, app));
    let choices = choices(view, picked, cx).into_iter();
    Some(choices.fold(list, PickerList::choice))
}

pub(super) fn render(
    view: &Nodes,
    section: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let draft = &view.storages.draft;
    let adds = draft.changes.is_none();
    let title = match &draft.changes {
        Some(name) => say!(change_settings_of_name, name),
        None => say!(add_storage).to_owned(),
    };
    let is_said_above = adds & !super::is_beside_the_list(cx);
    let section = section.children(
        (!is_said_above).then(|| super::head("nodes-storage-title", title, ladder, theme)),
    );
    let offered = &*view.storages.offered;
    if adds {
        if let Some(refusal) = offered.failed() {
            let why = design::sentence(refusal);
            let retry = clicked(cx, |view, cx| view.read_offered(cx));
            let why = design::refused("nodes-storage-kinds", why, ladder, theme, retry);
            return section.child(why).child(cancel_alone(ladder, theme, cx));
        }
        if offered.ready().is_none() {
            let reading = say!(reading_kinds_of_storage);
            let kinds = design::coming("nodes-storage-kinds", reading, ladder, theme).inset();
            let kinds = kinds.names(design::Lead::Nothing, design::placeholder::ROWS);
            let cancel = cancel_alone(ladder, theme, cx).motion(design::shows_if_it_lasts());
            return section.child(kinds.build()).child(cancel);
        }
        if view.kinds().is_empty() {
            let none = say!(no_app_here_runs_storage).to_owned();
            let none = parts::unread("nodes-storage-no-kind", none, theme);
            let software = parts::opens(view, Elsewhere::Software, ladder, theme);
            let cancel = cancel(ladder, theme, cx).into_any_element();
            let verbs = software.map(IntoElement::into_any_element).into_iter();
            return section.child(none).child(row_of(verbs.chain([cancel])));
        }
    }
    let mut parts: Vec<AnyElement> = Vec::new();
    if adds {
        parts.extend(whose(view, ladder, theme, cx));
    }
    parts.extend(fields(view, ladder, theme));
    if adds {
        parts.extend(rule(view, ladder, theme, cx));
    }
    let problem = draft.wrong_with(None).map(|problem| {
        let problem = told(problem, theme.danger, ladder);
        design::alerted(problem.id("nodes-storage-problem"))
    });
    let step = match (draft.voting, view.voting.votes()) {
        (true, true) => say!(place_works_voting_it_onto),
        (true, false) => say!(place_works_asking_for_approval),
        (false, _) => say!(node_is_trying_it_it),
    };
    let comes = view.draft_asks().filter(|_| adds).map(|asks| {
        let comes = vote_view::ui::comes_of_it(&asks.voters, asks.needed, view.storages.reader);
        design::quiet(comes, theme)
    });
    let trying = draft
        .busy()
        .then(|| design::under_way("nodes-storage-trying", step, theme));
    section
        .child(
            div()
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .children(parts),
        )
        .children(comes)
        .children(problem)
        .children(trying)
        .child(foot(view, adds, ladder, theme, cx))
}

fn whose(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Vec<AnyElement> {
    let draft = &view.storages.draft;
    let input = Input::new("nodes-storage-name", &draft.name, say!(name)).required(true);
    let name = design::field(input, ladder, theme)
        .label(say!(name))
        .when_some(draft.wrong_with_its_name(), design::Field::problem);
    let kind = view.draft_offered();
    let at = view.kinds().iter().position(|each| Some(each) == kind);
    let shown = kind.map_or_else(String::new, |kind| kind.form.title.clone());
    let shown = (shown, at.unwrap_or_default());
    let note = kind.map(|kind| kind.form.note.clone());
    let note = note.filter(|note| !note.is_empty());
    let kinds = picker(view, Picked::Kind, say!(kind), shown, ladder, theme, cx)
        .children(note.map(|note| design::row_caption(note, ladder, theme)));
    let mut parts = vec![name.into_any_element(), kinds.into_any_element()];
    let Some(own) = view.draft_own() else {
        let none = told(say!(none_of_your_nodes_can), theme.muted, ladder);
        parts.push(labelled(say!(runs_on), none, ladder, theme).into_any_element());
        return parts;
    };
    let key = &own.node.key;
    let at = view
        .free_nodes()
        .iter()
        .position(|each| each.node.key == *key);
    let shown = (node_words(view, key), at.unwrap_or_default());
    let nodes = picker(view, Picked::Node, say!(runs_on), shown, ladder, theme, cx);
    parts.push(nodes.into_any_element());
    let why = match hosting_view::barred(&own.node) {
        Some(why) => Some(told(why, theme.danger, ladder)),
        None => hosting_view::asks_first(&own.node).map(|asks| design::quiet(asks, theme)),
    };
    parts.extend(why.map(IntoElement::into_any_element));
    let members = view.nodes.ready().map_or(&[][..], Vec::as_slice);
    let validates = members
        .iter()
        .any(|node| node.key == *key && node.validator);
    let on_the_node = kind.is_some_and(|kind| kind.form.on_the_node);
    if validates && on_the_node {
        parts.push(design::quiet(say!(this_one_takes_disk_of), theme).into_any_element());
    }
    parts
}

fn fields(view: &Nodes, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let Some(target) = view.draft_target() else {
        return Vec::new();
    };
    let asks = target.form.asks();
    let fields = asks.iter().zip(&view.storages.draft.fields);
    let shown = fields.map(|(field, typed)| {
        let id = SharedString::from(field_id(&field.name));
        let wrong = view.storages.draft.wrong_with(Some(&id));
        let kept = field.secret && target.before(&field.name).is_some();
        let input = Input::new(id, typed, field.title.clone())
            .secure(field.secret)
            .required(!kept);
        let hint = match kept {
            true => say!(stays_as_it_was_unless).to_owned(),
            false => field.hint.clone(),
        };
        let shown = design::field(input, ladder, theme)
            .label(field.title.clone())
            .when_some(wrong, design::Field::problem);
        match hint.is_empty() {
            true => shown.into_any_element(),
            false => shown.caption(hint).into_any_element(),
        }
    });
    shown.collect()
}

/// The rule for when validators delete a file: a reader with no vote changes none and reads the one there is.
fn rule(view: &Nodes, ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Vec<AnyElement> {
    if !view.voting.votes() {
        let now = view.kept().map_or(0, |kept| kept.copies);
        return vec![super::stated(now, theme).into_any_element()];
    }
    let listed = view.kept().map_or(0, |kept| kept.each.len());
    let chosen = view.draft_copies();
    let mut parts = vec![copies(view, chosen, listed + 1, ladder, theme, cx).into_any_element()];
    if (chosen, listed) == (1, 0) {
        parts.push(design::quiet(say!(with_one_storage_losing_it), theme).into_any_element());
    }
    parts
}

fn cancel(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> design::Button<Click> {
    let press = clicked(cx, |view, cx| view.drop_draft(cx));
    let (id, label) = ("nodes-storage-cancel", say!(cancel));
    super::button(id, label, Kind::Outline, press, ladder, theme)
}

/// The form's presses: one row under one id whatever stands over it, so the keys stay on Cancel as the
/// kinds are read.
fn row_of(presses: impl IntoIterator<Item = AnyElement>) -> Stateful<Div> {
    super::verbs(presses).id("nodes-storage-presses")
}

fn cancel_alone(ladder: &Ladder, theme: &Theme, cx: &mut Context<Nodes>) -> Stateful<Div> {
    row_of([cancel(ladder, theme, cx).into_any_element()])
}

fn foot(
    view: &Nodes,
    adds: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let runs_nowhere = view
        .draft_own()
        .is_none_or(|own| hosting_view::barred(&own.node).is_some());
    let label = if adds { say!(add_storage) } else { say!(save) };
    let press = clicked(cx, |view, cx| view.send_draft(cx));
    let send = super::button(
        "nodes-storage-send",
        label,
        Kind::Primary,
        press,
        ladder,
        theme,
    )
    .enabled(!(adds && runs_nowhere))
    .busy(view.storages.draft.busy());
    let cancel = cancel(ladder, theme, cx).enabled(!view.storages.draft.voting);
    row_of([send.into_any_element(), cancel.into_any_element()])
}
