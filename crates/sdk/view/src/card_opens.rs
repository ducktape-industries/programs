//! A view in a link's card draws nothing until all it would show there is known, and then all of it at
//! once: what stands under the card moves with every height it takes, an Approve button among it, and
//! the card's arrow says that it is on its way only while it has none.
use crate::prelude::*;
use serde::{Deserialize, Serialize};

/// How what a card's link names stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linked {
    ToBeRead,
    Read,
    /// Refused, or gone: the card says so and waits for nothing beside it.
    Missing,
}

#[derive(Default, Serialize, Deserialize)]
pub struct CardOpens(Loadable<()>);

impl CardOpens {
    pub fn is_on_its_way(&self) -> bool {
        self.0.ready().is_none()
    }

    pub fn shows(&self, id: impl Into<ElementId>, card: impl IntoElement) -> AnyElement {
        match self.is_on_its_way() {
            true => div().id(id).w_full().into_any_element(),
            false => card.into_any_element(),
        }
    }

    pub fn settle<V: View>(
        &mut self,
        linked: Linked,
        held: impl FnOnce(&mut V) -> Option<&mut Self> + 'static,
        cx: &mut Context<V>,
    ) {
        match linked {
            Linked::Missing if self.is_on_its_way() => {
                self.0 = Loadable::Ready(());
                cx.notify();
            }
            Linked::Read if self.0.is_idle() => {
                self.0 = Loadable::Loading(cx.once_all_answered(|view, cx| {
                    if let Some(card) = held(view) {
                        card.0 = Loadable::Ready(());
                    }
                    cx.notify();
                }));
            }
            Linked::ToBeRead | Linked::Read | Linked::Missing => {}
        }
    }
}

#[cfg(test)]
mod tests;
