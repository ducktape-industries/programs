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
}
impl Resident {
    pub fn target(&self) -> Target {
        Target {
            key: self.key.clone(),
            feet: self.feet,
        }
    }
}
impl Town {
    pub(crate) fn resident_is_walking(&self, key: &Key) -> bool {
        let Key::Agent(account) = key;
        self.runtime
            .stay
            .controller
            .as_ref()
            .is_some_and(|controller| {
                controller.ready()
                    && controller
                        .mirror()
                        .players()
                        .any(|player| player.present && player.account == *account)
            })
    }

    pub(crate) fn refresh_proximity(&mut self, cx: &mut Context<Self>) {
        let local = self.runtime.visible
            && !self.runtime.stay.failed
            && self.runtime.session.connected
            && self
                .runtime
                .stay
                .controller
                .as_ref()
                .is_some_and(|c| c.ready());
        let feet = local
            .then_some(self.runtime.session.account)
            .flatten()
            .and_then(|account| {
                self.runtime
                    .stay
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
            .stay
            .residents
            .iter()
            .filter(|r| !self.resident_is_walking(&r.key))
            .map(Resident::target)
            .collect::<Vec<_>>();
        if self.runtime.stay.proximity.update(feet, &targets) {
            self.read_bound(cx);
        }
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
        self.refresh_proximity(cx);
        if self.runtime.stay.proximity.selected() != Some(key) {
            return;
        }
        let link = self
            .runtime
            .stay
            .residents
            .iter()
            .find(|r| &r.key == key)
            .and_then(|r| (self.actions(r).into_iter()).find(|(_, candidate)| candidate == action))
            .and_then(|(_, action)| {
                action.link(&self.runtime.session.chain_id, self.runtime.session.account)
            });
        let Some(link) = link else {
            return;
        };
        if !self.stop_for_control(window, cx) {
            return;
        }
        // `link.visit` owns routing and errors; it has no success receipt.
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
        let stop = self
            .runtime
            .stay
            .controller
            .as_mut()
            .map(|c| c.release_all(at));
        match stop {
            Some(Ok(send)) => {
                if let Some(send) = send {
                    self.dispatch(send, cx);
                }
            }
            Some(Err(error)) => {
                self.fail(
                    say!(
                        could_not_stop_before_opening,
                        error = format_args!("{:?}", error)
                    ),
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
