//! One thing's page: how many there are of it, large, since that is what it is opened for, then its
//! note, who added it, and what can be done with it.
use tally_contract::Thing;
use view::design::{self, Kind};
use view::prelude::*;

use super::{Look, column, pressed, refused, verbs};
use crate::Tally;

/// The thing as it was read by itself, or as the list has it until then.
fn known(view: &Tally, id: u64) -> Option<&Thing> {
    let open = view.open.ready().filter(|_| view.route.thing() == Some(id));
    let listed = || {
        let things = view.things.as_ref()?.rows();
        things.iter().find(|thing| thing.id == id)
    };
    match open {
        Some(open) => open.as_ref(),
        None => listed(),
    }
}

pub(super) fn page(view: &Tally, id: u64, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    if let Some(thing) = known(view, id) {
        return drawn(view, thing, look, cx);
    }
    if let Some(refusal) = view.open.failed() {
        let why = design::sentence(refusal);
        let why = say!(this_did_not_read, why = design::clause(&why));
        let retry = pressed(cx, |view, cx| {
            view.open.try_anew();
            view.read_open(cx);
        });
        return design::refused("tally-thing", why, ladder, theme, retry).into_any_element();
    }
    if view.open.ready().is_some() {
        let (title, hint) = (say!(nothing_is_here), say!(it_was_removed));
        return design::empty_state("tally-gone", "clipboard-list", title, hint, ladder, theme)
            .into_any_element();
    }
    let shapes = design::coming("tally-reading", say!(reading), ladder, theme)
        .inset()
        .head(design::Lead::Nothing)
        .facts(2);
    column(look).child(shapes.build()).into_any_element()
}

fn drawn(view: &Tally, thing: &Thing, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let name = design::heading("thing-name", thing.name.clone(), 1, theme);
    let count = design::grouped(thing.count);
    let count = div()
        .id("thing-count")
        .role(Role::Label)
        .aria_label(design::heard([say!(counted).into(), count.clone()]))
        .child(design::quiet(say!(counted), theme))
        .child(div().text_type(ladder.large).figures().child(count));
    let added_by = view.accounts.faces().name(thing.by);
    let added_by = added_by.map(|name| design::quiet(say!(added_by, name), theme));
    column(look)
        .child(name)
        .child(count)
        .when(!thing.note.is_empty(), |page| {
            page.child(thing.note.clone())
        })
        .children(added_by)
        .children(refused(view, look))
        .child(match view.removing == Some(thing.id) {
            true => sure_to_remove(view, thing, look, cx),
            false => acts(view, thing, look, cx),
        })
        .into_any_element()
}

fn acts(view: &Tally, thing: &Thing, look: Look, cx: &mut Context<Tally>) -> view::Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let of = thing.clone();
    let count = pressed(cx, move |view, cx| view.count(&of, cx));
    let count = design::button("thing-add-one", say!(count_one), ladder, theme, count)
        .kind(Kind::Primary)
        .busy(view.is_busy());
    let of = thing.clone();
    let change = pressed(cx, move |view, cx| view.begin_to_change(&of, cx));
    let change = design::button("thing-change", say!(change), ladder, theme, change);
    let id = thing.id;
    let remove = pressed(cx, move |view, cx| view.asks_to_remove(Some(id), cx));
    let remove = design::button("thing-remove", say!(remove), ladder, theme, remove);
    verbs(look)
        .child(count)
        .child(change.kind(Kind::Outline))
        .child(remove.kind(Kind::Quiet))
}

/// What cannot be taken back is asked once more, where it was pressed.
fn sure_to_remove(view: &Tally, thing: &Thing, look: Look, cx: &mut Context<Tally>) -> view::Div {
    let (ladder, theme) = (look.ladder, look.theme);
    let of = thing.clone();
    let remove = pressed(cx, move |view, cx| view.remove(&of, cx));
    let remove = design::button("thing-remove-surely", say!(remove), ladder, theme, remove)
        .kind(Kind::Danger)
        .busy(view.is_busy());
    let keep = pressed(cx, |view, cx| view.asks_to_remove(None, cx));
    let keep = design::button("thing-keep", say!(keep), ladder, theme, keep);
    let asked = say!(remove_it_and_its_count, name = thing.name);
    view::div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(asked)
        .child(verbs(look).child(remove).child(keep.kind(Kind::Quiet)))
}
