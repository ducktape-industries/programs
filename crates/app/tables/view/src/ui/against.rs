//! What a file says of the table it was dropped on, before any of it is taken: how many of its rows are new
//! there, how many say something else, and each of them on asking.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::Look;
use super::over::dropping;
use crate::Tables;
use crate::against::{Against, LISTED, Listed, Of};
use crate::file::Coming;
use crate::offers::Menu;

/// Whether the file goes into the table that is open, or becomes one of its own.
pub(super) fn where_it_goes(
    view: &Tables,
    coming: &Coming,
    look: Look,
    cx: &Context<Tables>,
) -> Option<Div> {
    let Look { ladder, theme, .. } = look;
    let against = coming.against.as_ref();
    if !against.is_some_and(Against::has_columns) {
        return None;
    }
    let table = super::table::name(view);
    let choices = [
        ("file-into", say!(into_this_table, table)),
        ("file-as-new", say!(as_a_new_table).to_owned()),
    ];
    let choices = choices.map(|(id, label)| (ElementId::Name(id.into()), label.into()));
    let picks = cx.processor(|view: &mut Tables, picked: usize, _, cx| {
        view.goes_into_the_table(picked == 0, cx);
    });
    let picked = usize::from(coming.for_the_table().is_none());
    let label = say!(where_it_goes);
    let choice = design::segmented(
        "file-goes",
        label,
        ladder,
        theme,
        Some(picked),
        choices,
        picks,
    );
    Some(div().flex().child(choice))
}

/// What is taken where the file goes into the table, and by what its rows are found there.
pub(super) fn what_it_says(
    view: &Tables,
    against: &Against,
    look: Look,
    cx: &Context<Tables>,
) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if !against.is_worked_out() {
        let coming = design::coming("file-against", say!(reading_the_table), ladder, theme);
        return vec![coming.build().into_any_element()];
    }
    let met = &against.met;
    let lines = [Of::New, Of::Changed, Of::Same, Of::Gone];
    let lines = lines.map(|of| line(view, against, of, look, cx));
    let lines = div()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme.border)
        .children(lines);
    let name = |column: u32| view.open.column(column).map(|column| column.name.clone());
    let left_out = against.left_out.join(", ");
    let left_out = (!left_out.is_empty()).then(|| say!(no_column_here, columns = left_out));
    let choices = met.choices.iter().filter_map(|(column, choices)| {
        let choices = choices.join(", ");
        Some(say!(new_choices, column = name(*column)?, choices))
    });
    let by = against.by.and_then(name);
    let unclear = by.filter(|_| met.unclear > 0);
    let unclear = unclear.map(|column| say!(rows_alike, rows = met.unclear as u64, column));
    let stays = say!(stays_in_the_table).to_owned();
    let notes = unclear.into_iter().chain(choices).chain(left_out);
    let notes = notes.chain([stays]).map(|note| design::quiet(note, theme));
    let mut parts = vec![matched_by(view, against, look, cx).into_any_element()];
    parts.push(lines.into_any_element());
    parts.extend(notes.map(IntoElement::into_any_element));
    parts
}

fn matched_by(view: &Tables, against: &Against, look: Look, cx: &Context<Tables>) -> Div {
    let Look { ladder, theme, .. } = look;
    let column = against.by.and_then(|by| view.open.column(by));
    let Some(column) = column else {
        return design::quiet(say!(no_column_tells), theme);
    };
    let opens = cx.listener(|view: &mut Tables, click: &ClickEvent, window, cx| {
        view.opens_menu(Menu::MatchBy, click, window, cx);
    });
    let name = column.name.clone();
    let named = say!(rows_matched_by, column = name.clone());
    let button = design::button("file-key", name, ladder, theme, opens)
        .small()
        .named(named)
        .drops(view.has_open(Menu::MatchBy));
    let button = dropping(view, Menu::MatchBy, button, cx);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(say!(rows_are_matched_by))
        .child(button)
}

/// How many rows of a kind there are, and under it which.
fn line(view: &Tables, against: &Against, of: Of, look: Look, cx: &Context<Tables>) -> Div {
    let Look { ladder, theme, .. } = look;
    let count = against.met.count(of);
    let rows = count as u64;
    let (id, icon, said) = match of {
        Of::New => ("file-new", "plus", say!(rows_new, rows)),
        Of::Changed => ("file-changed", "pencil", say!(rows_changed, rows)),
        Of::Same => ("file-same", "equal", say!(rows_the_same, rows)),
        Of::Gone => ("file-gone", "minus", say!(rows_gone, rows)),
    };
    let is_unfolded = against.unfolded == Some(of);
    let sees = ((of != Of::Same) & (count > 0)).then(|| {
        let toggles = cx.listener(move |view: &mut Tables, _: &ClickEvent, _, cx| {
            view.unfolds(of, cx);
        });
        sees(id, &said, is_unfolded, look, toggles)
    });
    let head = div()
        .flex()
        .items_center()
        .gap(space::SM)
        .min_h(ladder.control)
        .child(design::icon(icon, ladder.icon_row).text_color(theme.muted))
        .child(design::beside(div().child(said)).flex_1())
        .children(sees);
    let listed = is_unfolded.then(|| listed(view, against, of, look));
    div()
        .flex()
        .flex_col()
        .py(space::XXS)
        .border_b_1()
        .border_color(theme.border)
        .child(head)
        .children(listed)
}

fn listed(view: &Tables, against: &Against, of: Of, look: Look) -> Stateful<Div> {
    let rows = view.listed(against, of).into_iter().enumerate();
    let rows = rows.map(|(at, row)| one(at, row, look)).collect();
    list("file-listed", rows, against.met.count(of), look)
}

/// The button that lists what is counted beside it, or puts it away.
fn sees<F>(
    id: impl Into<ElementId>,
    said: &str,
    is_unfolded: bool,
    look: Look,
    toggles: F,
) -> design::Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let words = match is_unfolded {
        true => say!(fold_them),
        false => say!(see_them),
    };
    design::button(id, words, look.ladder, look.theme, toggles)
        .kind(design::Kind::Quiet)
        .small()
        .named(format!("{said}: {words}"))
}

/// The first rows of so many.
pub(super) fn list(
    id: &'static str,
    rows: Vec<Stateful<Div>>,
    of: usize,
    look: Look,
) -> Stateful<Div> {
    let more = of.saturating_sub(LISTED) as u64;
    let more = (more > 0).then(|| design::quiet(say!(more_rows, rows = more), look.theme));
    div()
        .id(id)
        .role(Role::List)
        .aria_label(say!(rows_listed))
        .flex()
        .flex_col()
        .gap(space::XS)
        .pl(space::LG)
        .pb(space::SM)
        .children(rows)
        .children(more)
}

fn one(at: usize, row: Listed, look: Look) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let aloud = row.changes.iter().map(|(column, was, to)| {
        say!(
            changes_to,
            column = column.clone(),
            was = was.clone(),
            to = to.clone()
        )
    });
    let aloud: Vec<String> = std::iter::once(row.name.clone()).chain(aloud).collect();
    let changes = row.changes.into_iter().map(|(column, was, to)| {
        let was = (!was.is_empty()).then(|| div().line_through().child(was));
        let to = div().text_color(theme.foreground).child(to);
        div()
            .flex()
            .flex_wrap()
            .gap(space::XS)
            .text_color(theme.muted)
            .child(column)
            .children(was)
            .child(to)
    });
    div()
        .id(SharedString::from(format!("file-row-{at}")))
        .role(Role::ListItem)
        .aria_label(aloud.join(", "))
        .flex()
        .flex_wrap()
        .gap_x(space::MD)
        .child(div().text_type(ladder.label).child(row.name))
        .children(changes)
}
