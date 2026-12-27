//! A card's frame is to come from the press that unfolds the card until it has a height or its view
//! stopped. The host says nothing of a load in content, so the card's arrow does.
use super::*;
use crate::{Entity, FrameStopped, sensor};
use std::rc::Rc;

const TALLEST_WITH_NOTHING_IN_IT: Pixels = px(4.);

struct Frame {
    link: String,
    is_to_come: Entity<bool>,
}

pub(super) struct CardsFrame(Rc<Frame>);

impl CardsFrame {
    pub(super) fn kept(link: &str, cx: &mut App) -> Self {
        let is_still = |frame: &Frame| frame.link == link;
        Self(cx.keeps_while_drawn(is_still, |cx| Frame {
            link: link.to_owned(),
            is_to_come: cx.new(|_| true),
        }))
    }

    pub(super) fn is_to_come(&self) -> bool {
        self.0.is_to_come.tells(|is_to_come| *is_to_come)
    }

    fn ends_the_wait(&self) -> impl Fn(&mut App) + use<> {
        let is_to_come = self.0.is_to_come.clone();
        move |cx| {
            is_to_come.update(cx, |is_to_come, cx| {
                *is_to_come = false;
                cx.notify();
            });
        }
    }

    pub(super) fn on_stopped(&self) -> impl Fn(&FrameStopped, &mut Window, &mut App) + use<> {
        let ends_the_wait = self.ends_the_wait();
        move |_, _, cx| ends_the_wait(cx)
    }

    pub(super) fn heard(&self, id: &str, shown: impl IntoElement) -> Div {
        let hears = self.is_to_come().then(|| {
            let ends_the_wait = self.ends_the_wait();
            sensor(format!("{id}-opens"), div().size_full())
                .absolute()
                .inset_0()
                .on_bounds(move |frame, _, cx| {
                    if frame.size.height > TALLEST_WITH_NOTHING_IN_IT {
                        ends_the_wait(cx);
                    }
                })
        });
        div().relative().w_full().child(shown).children(hears)
    }
}

pub(super) fn arrow_then_circle(size: Rems, tone: Hsla) -> Div {
    motion::fold_mark_until_it_lasts(size, progress::turning("circle", size, tone))
}

#[cfg(test)]
mod tests;
