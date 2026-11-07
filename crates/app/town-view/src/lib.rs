mod navigation;
mod phaser;
mod resident;
mod resident_live;
mod resident_parent;
mod resident_seats;
mod resident_storage;
mod town_asset_changes;
mod town_assets;
mod town_read_budget;
mod village;
mod village_data;
mod village_live;
mod village_refresh;
mod village_ui;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use town::{Pose, model};
use town_session_client::{
    controller::{Controller, Send},
    receipts::Token,
};
use view::prelude::*;
use view::{AnimationFrame, AnimationFrameRequest};

#[derive(Default)]
struct Runtime {
    phaser: phaser::Bridge,
    residents: Vec<village_ui::Resident>,
    proximity: village::Proximity,
    village: village_live::Live,
    resident_scope: Option<resident_live::Scope>,
    resident_watch: Option<Task<()>>,
    resident_epoch: u64,
    resident_metadata: resident_live::Live,
    identity_epoch: u64,
    session: Session,
    visible: bool,
    touch: bool,
    failed: bool,
    status: String,
    controller: Option<Controller>,
    poses: Vec<(u64, Pose)>,
    last_at: u64,
    watch: Option<Task<()>>,
    facts: Option<Task<()>>,
    visibility: Option<Task<()>>,
    sends: BTreeMap<Token, Task<()>>,
    watch_epoch: u64,
    send_epoch: u64,
    frame_epoch: u64,
    frame: Option<(u64, AnimationFrameRequest)>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Town {
    #[serde(skip)]
    runtime: Runtime,
}
impl View for Town {
    const NAME: &'static str = "Town";
    const GROUP: &'static str = "More";
    const DESCRIPTION: &'static str = "A shared field. Walk with arrows or WASD.";
    const ICON: &'static str = "icons/map.svg";
    const TINT: Tint = Tint::Lime;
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
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.runtime.touch = window.touch();
        self.runtime.status = "Connecting to Town…".into();
        self.check_phaser_host(cx);
        self.runtime.village.status = "Village directory not yet loaded".into();
        self.runtime.facts = Some(cx.follow::<HostSession>((), |this, item, cx| match item {
            Ok(session) => this.session_changed(session, cx),
            Err(e) => this.fail(format!("Connection: {e}"), cx),
        }));
        self.runtime.visibility = Some(cx.follow::<HostVisible>((), |this, item, cx| match item {
            Ok(visible) => this.visibility_changed(visible, cx),
            Err(e) => this.fail(format!("Visibility: {e}"), cx),
        }));
    }
}
impl Town {
    fn bump(epoch: &mut u64) {
        *epoch = epoch.checked_add(1).expect("Town generation exhausted");
    }
    fn invalidate_frames(&mut self) {
        Self::bump(&mut self.runtime.frame_epoch);
    }
    fn close_watch(&mut self) {
        self.runtime.watch.take();
        self.runtime.sends.clear();
        if let Some(c) = &mut self.runtime.controller {
            c.close();
        }
        Self::bump(&mut self.runtime.watch_epoch);
        Self::bump(&mut self.runtime.send_epoch);
        self.invalidate_frames();
    }
    fn fail(&mut self, reason: String, cx: &mut Context<Self>) {
        self.close_watch();
        self.runtime.failed = true;
        self.clear_residents();
        self.runtime.proximity.clear();
        self.runtime.status = reason;
        cx.notify();
    }
    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let old = &self.runtime.session;
        let identity_changed = old.account != session.account
            || old.chain_id != session.chain_id
            || old.signer != session.signer;
        if identity_changed {
            Self::bump(&mut self.runtime.identity_epoch);
            self.clear_residents();
            self.clear_village();
            self.close_watch();
            self.runtime.controller = None;
            self.runtime.poses.clear();
            self.runtime.residents.clear();
            self.runtime.proximity.clear();
            self.runtime.failed = false;
        }
        self.runtime.session = session;
        if !self.runtime.session.connected {
            if let Some(c) = &mut self.runtime.controller {
                c.reopening();
                let _ = c.release_all(self.runtime.last_at);
            }
            self.runtime.sends.clear();
            Self::bump(&mut self.runtime.send_epoch);
            self.invalidate_frames();
            self.runtime.status = "Reconnecting…".into();
        } else {
            self.open_watch(cx);
        }
        self.watch_village(cx);
        self.watch_residents(cx);
        cx.notify();
    }
    fn open_watch(&mut self, cx: &mut Context<Self>) {
        if self.runtime.watch.is_some()
            || self.runtime.failed
            || !self.runtime.visible
            || !self.runtime.session.connected
        {
            return;
        }
        let Some(account) = self.runtime.session.account else {
            self.runtime.status = "Sign in to join Town".into();
            return;
        };
        let controller = match Controller::new(account) {
            Ok(c) => c,
            Err(e) => {
                self.fail(format!("Controller: {e:?}"), cx);
                return;
            }
        };
        self.runtime.controller = Some(controller);
        self.runtime.status = "Joining Town…".into();
        Self::bump(&mut self.runtime.watch_epoch);
        let generation = self.runtime.watch_epoch;
        self.runtime.watch = Some(cx.follow::<SessionWatch>(
            town::ROOM.to_owned(),
            move |this, item, cx| {
                if this.runtime.watch_epoch != generation {
                    return;
                }
                match item {
                    Ok(item) => this.session_item(item, cx),
                    Err(e) => this.fail(format!("Town unavailable: {e}"), cx),
                }
            },
        ));
    }
    fn visibility_changed(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.runtime.visible == visible {
            return;
        }
        self.runtime.visible = visible;
        self.watch_village(cx);
        self.watch_residents(cx);
        if !visible {
            self.runtime.proximity.clear();
        }
        self.invalidate_frames();
        if !visible {
            let send = self
                .runtime
                .controller
                .as_mut()
                .map(Controller::hidden)
                .transpose();
            match send {
                Ok(Some(Some(send))) => self.dispatch(send, cx),
                Ok(_) => {}
                Err(e) => self.fail(format!("Could not stop: {e:?}"), cx),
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
                self.runtime.sends.clear();
                Self::bump(&mut self.runtime.send_epoch);
                self.invalidate_frames();
            }
            SessionItem::Tick { at_micros, .. } => {
                self.runtime.last_at = self.runtime.last_at.max(*at_micros);
            }
            SessionItem::Reopening => {
                self.runtime.sends.clear();
                Self::bump(&mut self.runtime.send_epoch);
                self.invalidate_frames();
                self.runtime.status = "Reconnecting…".into();
            }
            SessionItem::Rejected { .. } => {}
        }
        let Some(c) = &mut self.runtime.controller else {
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
                    self.runtime.status = "Arrow keys or WASD · click the field to walk".into();
                }
                if let Some(send) = send {
                    self.dispatch(send, cx);
                }
                self.refresh(self.runtime.last_at, cx);
                if matches!(item, SessionItem::Reset { .. } | SessionItem::Reopening) {
                    self.watch_residents(cx);
                }
            }
            Err(e) => self.fail(format!("Town paused: {e:?}"), cx),
        }
        cx.notify();
    }
    fn dispatch(&mut self, send: Send, cx: &mut Context<Self>) {
        let watch_epoch = self.runtime.watch_epoch;
        let send_epoch = self.runtime.send_epoch;
        let token = send.token;
        // Ask synchronously inside the input callback: preserves the gesture
        // and send order. The task only waits for the already-issued request.
        let answer = cx.host().ask::<SessionSendInput>(SessionSend {
            room: town::ROOM.into(),
            body: send.body,
        });
        let task = cx.spawn(async move |this, cx| {
            let answer = answer.await;
            let _ = this.update(cx, move |this, cx| {
                if this.runtime.watch_epoch != watch_epoch || this.runtime.send_epoch != send_epoch
                {
                    return;
                }
                this.runtime.sends.remove(&token);
                match answer {
                    Ok(receipt) => {
                        let result = this
                            .runtime
                            .controller
                            .as_mut()
                            .map(|c| c.queued(token, receipt));
                        if let Some(Err(e)) = result {
                            this.fail(format!("Input refused: {e:?}"), cx);
                        } else {
                            this.refresh(this.runtime.last_at, cx);
                            cx.notify();
                        }
                    }
                    Err(e) => this.fail(format!("Input not queued: {e}"), cx),
                }
            });
        });
        self.runtime.sends.insert(token, task);
    }
    fn refresh(&mut self, at: u64, cx: &mut Context<Self>) {
        if !self.runtime.visible {
            return;
        }
        let Some(c) = self.runtime.controller.as_mut().filter(|c| c.ready()) else {
            return;
        };
        match c.sample(at) {
            Ok(poses) => {
                if poses != self.runtime.poses {
                    self.runtime.poses = poses;
                    self.refresh_proximity();
                    cx.notify();
                }
            }
            Err(e) => self.fail(format!("Town paused: {e:?}"), cx),
        }
    }
    fn cancel_frame(&mut self, window: &mut Window) {
        if let Some((_, r)) = self.runtime.frame.take() {
            window.cancel_animation_frame(r);
        }
    }
    fn frames(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.runtime.visible
            && self
                .runtime
                .controller
                .as_ref()
                .is_some_and(|c| c.ready() && self.runtime.poses.iter().any(|(_, p)| p.moving));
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
            Some(Err(e)) => self.fail(format!("Could not send input: {e:?}"), cx),
            _ => {}
        }
        self.refresh(at, cx);
        self.frames(window, cx);
    }
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.close_watch();
        self.runtime.failed = false;
        self.open_watch(cx);
        self.watch_residents(cx);
        cx.notify();
    }
}
fn pixels(units: i64) -> f32 {
    (units as f64 / model::UNITS_PER_PIXEL as f64) as f32
}
impl Render for Town {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_phaser(window, cx)
    }
}

export_view!(Town);

#[cfg(test)]
mod tests;
