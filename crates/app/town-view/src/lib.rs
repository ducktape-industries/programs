//! Town: a shared field walked in a live session. `Runtime` holds what the host says and the page,
//! `Stay` what one person holds on one network. A draw only reads: what follows from an update,
//! down to what the page is sent, is worked out in `settle`.

#[macro_use(say)]
extern crate view as _;

mod directory;
mod door;
mod navigation;
mod page;
mod phaser;
mod resident;
mod resident_seats;
mod residents;
mod village;
mod village_live;
mod village_ui;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use town_contract::{Pose, model};
use town_session_client::{
    controller::{Controller, Send},
    receipts::Token,
};
use view::prelude::*;
use view::{AnimationFrame, AnimationFrameRequest};

#[derive(Default)]
struct Runtime {
    phaser: phaser::Bridge,
    stay: Stay,
    session: Session,
    visible: bool,
    touch: bool,
    status: String,
    last_at: u64,
    // The page names the turn its input answers, so what it sent for an earlier one is dropped.
    turn: u64,
    frame_epoch: u64,
    frame: Option<(u64, AnimationFrameRequest)>,
}

// What one person holds in Town on one network: another session begins with none of it.
#[derive(Default)]
struct Stay {
    page: page::Page,
    door: door::Door,
    village: village_live::Live,
    residents: Vec<village_ui::Resident>,
    proximity: village::Proximity,
    controller: Option<Controller>,
    poses: Vec<(u64, Pose)>,
    watch: Option<Task<()>>,
    sends: BTreeMap<Token, Task<()>>,
    failed: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Town {
    #[serde(skip)]
    runtime: Runtime,
}
impl View for Town {
    const NAME: &'static str = crate::sentences::town.english();
    const GROUP: &'static str = crate::sentences::more.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/map.svg";
    const TINT: Tint = Tint::Lime;
    const SHORTCUTS: &'static [view::Shortcut] = phaser::SHORTCUTS;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Web,
        Capability::Session,
        Capability::Link,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
        Capability::Chain,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.runtime.status = say!(connecting_to_town).into();
        self.check_phaser_host(cx);
        cx.follow::<HostSession>((), |this, item, cx| match item {
            Ok(session) => this.session_changed(session, cx),
            Err(e) => this.fail(say!(connection_why, why = e), cx),
        })
        .detach();
        cx.follow::<HostVisible>((), |this, item, cx| match item {
            Ok(visible) => this.visibility_changed(visible, cx),
            Err(e) => this.fail(say!(visibility_why, why = e), cx),
        })
        .detach();
        cx.observe_self(Self::settle).detach();
    }
}
impl Town {
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.runtime.touch = cx.touch();
        self.frames(window, cx);
        self.refresh_proximity(cx);
        self.offer();
        self.present(cx);
    }
    fn bump(epoch: &mut u64) {
        *epoch = epoch.checked_add(1).expect("Town generation exhausted");
    }
    fn invalidate_frames(&mut self) {
        Self::bump(&mut self.runtime.frame_epoch);
    }
    fn begin_turn(&mut self) {
        self.runtime.stay.sends.clear();
        Self::bump(&mut self.runtime.turn);
        self.invalidate_frames();
    }
    fn close_watch(&mut self) {
        self.runtime.stay.watch.take();
        if let Some(c) = &mut self.runtime.stay.controller {
            c.close();
        }
        self.begin_turn();
    }
    fn fail(&mut self, reason: String, cx: &mut Context<Self>) {
        self.close_watch();
        self.runtime.stay.failed = !self.runtime.stay.door.is_shut();
        self.runtime.status = reason;
        cx.notify();
    }
    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let old = &self.runtime.session;
        let same_reader = old.account == session.account
            && old.chain_id == session.chain_id
            && old.signer == session.signer;
        if !same_reader {
            self.runtime.stay = Stay::default();
            self.begin_turn();
        }
        self.runtime.session = session;
        if !self.runtime.session.connected {
            if let Some(c) = &mut self.runtime.stay.controller {
                c.reopening();
                let _ = c.release_all(self.runtime.last_at);
            }
            self.begin_turn();
            self.runtime.status = say!(reconnecting).into();
        } else {
            self.open_watch(cx);
        }
        self.hold_page(cx);
        self.follow_door(cx);
        self.follow_village(cx);
        cx.notify();
    }
    fn open_watch(&mut self, cx: &mut Context<Self>) {
        if self.runtime.stay.watch.is_some()
            || self.runtime.stay.failed
            || !self.runtime.visible
            || !self.runtime.session.connected
        {
            return;
        }
        let Some(account) = self.runtime.session.account else {
            self.runtime.status = say!(create_an_account_to_join).into();
            return;
        };
        if !self.runtime.stay.door.is_open() {
            return;
        }
        let controller = match Controller::new(account) {
            Ok(c) => c,
            Err(e) => {
                self.fail(say!(controller_why, why = format_args!("{:?}", e)), cx);
                return;
            }
        };
        self.runtime.stay.controller = Some(controller);
        self.runtime.status = say!(joining_town).into();
        self.begin_turn();
        self.runtime.stay.watch = Some(cx.follow::<SessionWatch>(
            town_contract::ROOM.to_owned(),
            |this, item, cx| match item {
                Ok(item) => this.session_item(item, cx),
                Err(e) => this.fail(say!(town_unavailable, why = e), cx),
            },
        ));
    }
    fn visibility_changed(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.runtime.visible == visible {
            return;
        }
        self.runtime.visible = visible;
        self.invalidate_frames();
        if !visible {
            let send = self
                .runtime
                .stay
                .controller
                .as_mut()
                .map(Controller::hidden)
                .transpose();
            match send {
                Ok(Some(Some(send))) => self.dispatch(send, cx),
                Ok(_) => {}
                Err(e) => self.fail(say!(could_not_stop, why = format_args!("{:?}", e)), cx),
            }
        } else {
            self.open_watch(cx);
            self.refresh(self.runtime.last_at, cx);
        }
        cx.notify();
    }
    fn session_item(&mut self, item: SessionItem, cx: &mut Context<Self>) {
        match &item {
            SessionItem::Reset { at_micros, .. } => {
                self.runtime.last_at = *at_micros;
                self.begin_turn();
            }
            SessionItem::Tick { at_micros, .. } => {
                self.runtime.last_at = self.runtime.last_at.max(*at_micros);
            }
            SessionItem::Reopening => {
                self.begin_turn();
                self.runtime.status = say!(reconnecting).into();
            }
            SessionItem::Rejected { .. } => {}
        }
        let Some(c) = &mut self.runtime.stay.controller else {
            return;
        };
        if matches!(item, SessionItem::Reset { .. } | SessionItem::Reopening) {
            c.reopening();
            let _ = c.release_all(self.runtime.last_at);
        }
        let result = c.apply(&item);
        match result {
            Ok(send) => {
                if c.ready() {
                    self.runtime.status = say!(click_field_to_walk).into();
                }
                if let Some(send) = send {
                    self.dispatch(send, cx);
                }
                self.refresh(self.runtime.last_at, cx);
            }
            Err(e) => self.fail(say!(town_paused, why = format_args!("{:?}", e)), cx),
        }
        cx.notify();
    }
    fn dispatch(&mut self, send: Send, cx: &mut Context<Self>) {
        let token = send.token;
        // Ask synchronously inside the input callback: preserves the gesture
        // and send order. The task only waits for the already-issued request.
        let answer = cx.host().ask::<SessionSendInput>(SessionSend {
            room: town_contract::ROOM.into(),
            body: send.body,
        });
        let task = cx.hear(answer, move |this, answer, cx| {
            this.runtime.stay.sends.remove(&token);
            let receipt = match answer {
                Ok(receipt) => receipt,
                Err(e) => return this.fail(say!(input_not_queued, why = e), cx),
            };
            let controller = this.runtime.stay.controller.as_mut();
            match controller.map(|c| c.queued(token, receipt)) {
                Some(Err(e)) => this.fail(say!(input_refused, why = format_args!("{:?}", e)), cx),
                Some(Ok(_)) | None => {
                    this.refresh(this.runtime.last_at, cx);
                    cx.notify();
                }
            }
        });
        self.runtime.stay.sends.insert(token, task);
    }
    fn refresh(&mut self, at: u64, cx: &mut Context<Self>) {
        if !self.runtime.visible {
            return;
        }
        let Some(c) = self.runtime.stay.controller.as_mut().filter(|c| c.ready()) else {
            return;
        };
        match c.sample(at) {
            Ok(poses) => {
                if poses != self.runtime.stay.poses {
                    self.runtime.stay.poses = poses;
                    cx.notify();
                }
            }
            Err(e) => self.fail(say!(town_paused, why = format_args!("{:?}", e)), cx),
        }
    }
    fn cancel_frame(&mut self, window: &mut Window) {
        if let Some((_, r)) = self.runtime.frame.take() {
            window.cancel_animation_frame(r);
        }
    }
    fn frames(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.runtime.visible
            && self.runtime.stay.controller.as_ref().is_some_and(|c| {
                c.ready() && self.runtime.stay.poses.iter().any(|(_, p)| p.moving)
            });
        if self
            .runtime
            .frame
            .as_ref()
            .is_some_and(|(epoch, _)| *epoch != self.runtime.frame_epoch)
            || !wanted
        {
            self.cancel_frame(window);
        }
        if wanted && self.runtime.frame.is_none() {
            let generation = self.runtime.frame_epoch;
            let request = window.request_animation_frame(cx.listener(
                move |this, frame: &AnimationFrame, window, cx| {
                    if generation != this.runtime.frame_epoch {
                        return;
                    }
                    this.runtime.frame = None;
                    if !this.runtime.visible {
                        return;
                    }
                    let at = frame.at.as_micros().min(u64::MAX as u128) as u64;
                    this.runtime.last_at = this.runtime.last_at.max(at);
                    this.refresh(at, cx);
                    this.frames(window, cx);
                },
            ));
            self.runtime.frame = Some((generation, request));
        }
    }
    fn input_result(
        &mut self,
        result: Option<Result<Option<Send>, town_session_client::controller::Error>>,
        at: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Some(Ok(Some(send))) => {
                self.invalidate_frames();
                self.dispatch(send, cx);
            }
            Some(Err(e)) => self.fail(
                say!(could_not_send_input, why = format_args!("{:?}", e)),
                cx,
            ),
            _ => {}
        }
        self.refresh(at, cx);
        self.frames(window, cx);
    }
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.close_watch();
        self.runtime.stay.failed = false;
        self.open_watch(cx);
        if self.runtime.session.account.is_some() {
            self.read_agents(cx);
        }
        cx.notify();
    }
}
fn pixels(units: i64) -> f32 {
    (units as f64 / model::UNITS_PER_PIXEL as f64) as f32
}
impl Render for Town {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scene = self.render_phaser(window, cx);
        if !window.touch() {
            return scene;
        }
        let theme = *cx.global::<Theme>();
        design::page(
            "town",
            say!(town),
            design::Nav::Child,
            &design::TOUCH,
            &theme,
        )
        .child(scene)
        .into_any_element()
    }
}

export_view!(Town);

#[cfg(test)]
mod tests;

view::sentences!();
