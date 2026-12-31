//! What is typed to add a thing or to change one.
use tally_contract::{NAME_AT_MOST, NOTE_AT_MOST};
use view::design::{self, Kind};
use view::prelude::*;

use super::{Look, column, pressed, refused, verbs};
use crate::Tally;
use crate::act::{Form, is_over};

pub(super) fn title(form: &Form) -> &'static str {
    match form.of {
        Some(_) => say!(change_a_thing),
        None => say!(add_a_thing),
    }
}

pub(super) fn page(view: &Tally, form: &Form, look: Look, cx: &mut Context<Tally>) -> AnyElement {
    let (ladder, theme) = (look.ladder, look.theme);
    let heading = design::heading("form-title", title(form), 1, theme);
    let submit = cx.listener(|view: &mut Tally, _: &(), _, cx| view.send_form(cx));
    let name = Input::new("form-name", &form.name, say!(name))
        .placeholder(say!(name_for_example))
        .required(true)
        .on_submit(submit);
    let name = design::field(name, ladder, theme).label(say!(name));
    let name = name.when(is_over(&form.name, NAME_AT_MOST), |name| {
        name.problem(say!(too_long, most = NAME_AT_MOST))
    });
    let note = Textarea::new("form-note", &form.note, say!(note));
    let note = design::field(note, ladder, theme)
        .label(say!(note))
        .caption(say!(what_the_note_is_for));
    let note = note.when(is_over(&form.note, NOTE_AT_MOST), |note| {
        note.problem(say!(too_long, most = NOTE_AT_MOST))
    });
    let send = match form.of {
        Some(_) => say!(save),
        None => say!(add),
    };
    let sends = pressed(cx, |view, cx| view.send_form(cx));
    let send = design::button("form-send", send, ladder, theme, sends)
        .kind(Kind::Primary)
        .enabled(form.is_whole())
        .busy(view.is_busy());
    let close = pressed(cx, |view, cx| view.close_form(cx));
    let cancel = design::button("form-cancel", say!(cancel), ladder, theme, close);
    column(look)
        .when(!look.alone, |page| page.child(heading))
        .child(name)
        .child(note)
        .children(refused(view, look))
        .child(verbs(look).child(send).child(cancel.kind(Kind::Quiet)))
        .into_any_element()
}
