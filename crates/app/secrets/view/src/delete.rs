//! Deleting a secret: the last row of its owner's page, and the question it asks first.
use view::AnyElement;
use view::design::{self, Ladder};
use view::prelude::*;

use crate::ui::{Question, is_by_keys, refused_here};
use crate::value::Shown;
use crate::{At, Secrets, words};

const ASKS: &str = "secret-delete";
const DELETES: &str = "secret-delete-yes";

pub(crate) fn drawn(
    view: &Secrets,
    secret: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Option<AnyElement> {
    let stands = secret.open.stands.ready()?.as_ref()?;
    let open = secret.entity.clone();
    if !secret.open.is_deleting {
        let asks = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
            open.update(cx, |open, cx| open.asks_to_delete(true, cx));
            if is_by_keys(pressed) {
                window.focus(DELETES);
            }
        });
        let row = design::sheet_row(ASKS, say!(delete), ladder, theme, asks);
        let flush = div().mx(-design::space::BLOCK);
        let flush = flush.child(row.icon("trash").danger());
        return Some(apart(flush));
    }
    let busy = view.out.is_some();
    let deleted = open.clone();
    let deletes = cx.listener(move |view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        view.delete(deleted.clone(), is_by_keys(pressed), cx)
    });
    let leave = cx.listener(
        move |view: &mut Secrets, pressed: &ClickEvent, window, cx| {
            open.update(cx, |open, cx| open.asks_to_delete(false, cx));
            view.leaves(At::Delete, cx);
            if is_by_keys(pressed) {
                window.focus(ASKS);
            }
        },
    );
    let question = Question {
        id: "secret-delete-ask",
        asked: words::delete_ask(&secret.open.name),
        said: words::delete_said(stands.let_in().next().is_some()),
        refused: refused_here(view, At::Delete, theme),
    };
    let deletes = design::button(DELETES, say!(delete), ladder, theme, deletes)
        .kind(design::Kind::Danger)
        .busy(busy);
    let leave = design::button("secret-delete-no", say!(cancel), ladder, theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    Some(apart(question.drawn(deletes, leave, ladder, theme)))
}

/// Away from the box over it, which shares the secret.
fn apart(deletes: impl IntoElement) -> AnyElement {
    div()
        .pt(design::space::SM)
        .child(deletes)
        .into_any_element()
}
