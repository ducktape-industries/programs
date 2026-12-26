//! One place of a screen that shows one thing after another, such as a tab's page or a range's
//! figures: what stands there stays until the next is read, and a read that lasts is shown over it.
use std::any::Any;
use std::rc::Rc;

use crate::element::Lowering;
use crate::prelude::*;
use crate::{Div, Stateful, relative, wire};

#[derive(PartialEq)]
struct Of {
    which: ElementId,
    is_read: bool,
}

fn outlasts(kept: &dyn Any, next: &dyn Any) -> bool {
    let both = kept.downcast_ref::<Of>().zip(next.downcast_ref::<Of>());
    both.is_some_and(|(kept, next)| !next.is_read & (kept.which != next.which))
}

/// Made by [`Context::until_read`](crate::Context::until_read).
pub struct UntilRead {
    frame: Stateful<Div>,
    stands: Memo,
    comes: Memo,
}

impl Element for UntilRead {
    fn id(&self) -> Option<ElementId> {
        Element::id(&self.frame)
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self {
            frame,
            stands,
            comes,
        } = *self;
        let comes = lowering.outlasts(&stands).then_some(comes);
        let frame = frame.relative().child(stands).children(comes);
        Element::lower(Box::new(frame), lowering)
    }
}

impl IntoElement for UntilRead {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

/// The page to come over the one that stands, unseen for a while. It wears the id it stands with
/// later, so a field typed in here keeps the keys then.
fn comes_over(page: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    page.absolute()
        .inset_0()
        .occlude()
        .bg(theme.background)
        .motion(design::shows_over_what_stands())
        .child(keeps_presses_off())
}

/// What nobody sees yet takes no press: this lies in front of it until it shows, and is gone then.
fn keeps_presses_off() -> Stateful<Div> {
    div()
        .id("unseen")
        .absolute()
        .top_0()
        .left_0()
        .size(relative(0.))
        .occlude()
        .motion(design::covers_what_is_unseen())
}

impl<V: 'static> Context<'_, V> {
    /// `frame`, a place of what this entity draws that shows one thing after another. `which` names
    /// the one it is asked for now and is the id of what `build` draws, so nothing of the last (how
    /// far it was scrolled) is the next one's. What stands there stays, out of a pointer's reach,
    /// until `is_read` says the next has all it opens with, refused or not; a read that lasts shows
    /// what `build` draws meanwhile over it. Where nothing stood, that is drawn at once.
    pub fn until_read(
        &self,
        frame: Stateful<Div>,
        which: impl Into<ElementId>,
        is_read: bool,
        build: impl Fn(&mut V, &mut Window, &mut Context<V>) -> Div + 'static,
    ) -> UntilRead {
        let which = which.into();
        let of = || Of {
            which: which.clone(),
            is_read,
        };
        let page = {
            let which = which.clone();
            move |view: &mut V, window: &mut Window, cx: &mut Context<V>| {
                cx.app.inner.reads(cx.entity.id, std::any::type_name::<V>());
                build(view, window, cx).id(which.clone())
            }
        };
        let page = Rc::new(page);
        let (theme, coming) = (*self.global::<Theme>(), page.clone());
        let mut stands = self.memo("stands", of(), move |view, window, cx| {
            page(view, window, cx)
        });
        stands.recipe.outlasts = outlasts;
        let comes = self.memo("comes", of(), move |view, window, cx| {
            comes_over(coming(view, window, cx), &theme)
        });
        UntilRead {
            frame,
            stands,
            comes,
        }
    }
}
