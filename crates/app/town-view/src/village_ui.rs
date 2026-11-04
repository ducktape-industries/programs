//! Renderer-independent residents, proximity and validated conversation actions.
use crate::{
    Town,
    navigation::Talk,
    village::{Key, Point, Target},
};
use view::prelude::*;

#[derive(Clone)]
pub(crate) struct Resident {
    pub key: Key,
    pub feet: Point,
    pub name: String,
    /// Authenticated identity handle, separate from the display label.
    pub account_name: Option<String>,
    pub actions: Vec<(String, Talk)>,
    /// Presentation clone positions only; semantic count stays in detail.
    pub offsets: Vec<Point>,
}
impl Resident {
    pub fn is_chief(&self) -> bool {
        self.account_name.as_deref() == Some("chief")
    }
    pub fn target(&self, offset: Point) -> Target {
        Target {
            key: self.key.clone(),
            feet: Point::new(self.feet.x + offset.x, self.feet.y + offset.y),
        }
    }
}
impl Town {
    /// Verified membership, not a sampled/rendered pose, owns presence.
    /// Keep the resident/cache/seat intact while its owner walks; suppress
    /// only ambient paint and nearby actions so departure needs no reload.
    pub(crate) fn resident_is_walking(&self, key: &Key) -> bool {
        let Key::Agent(account) = key;
        self.runtime.controller.as_ref().is_some_and(|controller| {
            controller.ready()
                && controller
                    .mirror()
                    .players()
                    .any(|player| player.present && player.account == *account)
        })
    }

    pub(crate) fn refresh_proximity(&mut self) {
        let local = self.runtime.visible
            && !self.runtime.failed
            && self.runtime.session.connected
            && self.runtime.controller.as_ref().is_some_and(|c| c.ready());
        let feet = local
            .then_some(self.runtime.session.account)
            .flatten()
            .and_then(|account| {
                self.runtime
                    .poses
                    .iter()
                    .find(|(a, _)| *a == account)
                    .map(|(_, p)| {
                        Point::new(
                            crate::pixels(p.position.x).round() as i32,
                            crate::pixels(p.position.y).round() as i32,
                        )
                    })
            });
        let targets = self
            .runtime
            .residents
            .iter()
            .filter(|r| r.is_chief() && !self.resident_is_walking(&r.key))
            .flat_map(|r| r.offsets.iter().map(|offset| r.target(*offset)))
            .collect::<Vec<_>>();
        self.runtime.proximity.update(feet, &targets);
    }

    pub(crate) fn talk_to(
        &mut self,
        key: &Key,
        action: &Talk,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Revalidate selection and the exact action against the CURRENT roster
        // and identity. A click callback captured by an old frame cannot open
        // a removed NPC, a previous network's link, or another person's DM.
        // Click currently has no timestamp. Use the latest sampled pose and
        // stop on that existing clock; do not invent click-time precision.
        // A timestamped keyboard activation may advance the sample. The exact
        // account/action is still revalidated, never retargeted by proximity.
        let at = window
            .event_at()
            .map(|at| at.as_micros().min(u64::MAX as u128) as u64)
            .unwrap_or(self.runtime.last_at)
            .max(self.runtime.last_at);
        self.runtime.last_at = at;
        self.refresh(at, cx);
        self.refresh_proximity();
        if self.runtime.proximity.selected() != Some(key) {
            return;
        }
        let link = self
            .runtime
            .residents
            .iter()
            .find(|r| &r.key == key)
            .and_then(|r| r.actions.iter().find(|(_, candidate)| candidate == action))
            .and_then(|(_, action)| {
                action.link(&self.runtime.session.chain_id, self.runtime.session.account)
            });
        let Some(link) = link else {
            return;
        };
        if !self.stop_for_control(window, cx) {
            return;
        }
        // Existing LinkOpen owns routing and errors; it has no success receipt.
        // No chat/harness op, synthetic message, or generation request here.
        cx.host().open_link(&link);
        cx.notify();
    }

    pub(crate) fn stop_for_control(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let at = window
            .event_at()
            .map(|at| at.as_micros().min(u64::MAX as u128) as u64)
            .unwrap_or(self.runtime.last_at)
            .max(self.runtime.last_at);
        self.runtime.last_at = at;
        let stop = self.runtime.controller.as_mut().map(|c| c.release_all(at));
        match stop {
            Some(Ok(send)) => {
                if let Some(send) = send {
                    self.dispatch(send, cx);
                }
            }
            Some(Err(error)) => {
                self.fail(
                    format!("Could not stop before opening control: {error:?}"),
                    cx,
                );
                return false;
            }
            None => return false,
        }
        self.invalidate_frames();
        self.refresh(at, cx);
        self.frames(window, cx);
        true
    }
}
