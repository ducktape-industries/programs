//! Forge's notifier: with no pane open, it answers the sidebar which change an address belongs to.
//! It posts no notice: what a change tells the person is attribution's, raised by the sidebar in
//! forge's words, so what an earlier notifier of forge's posted is read as this one starts.
use view::Notifier;
use view::methods::{AnswerItemsOf, ItemsOfAnswer, NotifySeenAll, WatchItemsOfAsks, refusal};
use view::prelude::*;

#[derive(Default)]
pub struct ForgeItems;

impl Notifier for ForgeItems {
    const NAME: &'static str = crate::sentences::forge.english();
    const CAPABILITIES: &'static [Capability] = &[Capability::Notify];

    fn new(cx: &mut Context<Self>) -> Self {
        cx.host().notify::<NotifySeenAll>(());
        cx.follow::<WatchItemsOfAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                if let Some(answer) = ItemsOfAnswer::to(&asked, &crate::navigate::item_of) {
                    cx.host().notify::<AnswerItemsOf>(answer);
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx
                .host()
                .log(format!("{}: the item asks refused: {refused}", Self::NAME)),
        })
        .detach();
        Self
    }
}

#[cfg(test)]
mod tests;
