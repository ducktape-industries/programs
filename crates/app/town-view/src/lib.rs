use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
use town::{Facing, Pose, Position, model};
use town_session_client::{
    controller::{Controller, Send},
    receipts::Token,
};
use view::prelude::*;
use view::{AnimationFrame, AnimationFrameRequest};

const WORLD_WIDTH: f32 = 1920.;
const WORLD_HEIGHT: f32 = 1280.;
const HERO_SIZE: f32 = 96.;
const FOOT_LINE: f32 = 0.95;
const WALK_KEYS: [&str; 16] = [
    "left",
    "right",
    "up",
    "down",
    "a",
    "d",
    "w",
    "s",
    "shift-left",
    "shift-right",
    "shift-up",
    "shift-down",
    "shift-a",
    "shift-d",
    "shift-w",
    "shift-s",
];

struct Pictures {
    grass: Arc<Image>,
    hero: [[Arc<Image>; 4]; 4],
}

fn picture(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

impl Default for Pictures {
    fn default() -> Self {
        Self {
            grass: picture(include_bytes!("../assets/grass-world.png")),
            hero: [
                [
                    picture(include_bytes!("../assets/hero-down-0.png")),
                    picture(include_bytes!("../assets/hero-down-1.png")),
                    picture(include_bytes!("../assets/hero-down-2.png")),
                    picture(include_bytes!("../assets/hero-down-3.png")),
                ],
                [
                    picture(include_bytes!("../assets/hero-left-0.png")),
                    picture(include_bytes!("../assets/hero-left-1.png")),
                    picture(include_bytes!("../assets/hero-left-2.png")),
                    picture(include_bytes!("../assets/hero-left-3.png")),
                ],
                [
                    picture(include_bytes!("../assets/hero-right-0.png")),
                    picture(include_bytes!("../assets/hero-right-1.png")),
                    picture(include_bytes!("../assets/hero-right-2.png")),
                    picture(include_bytes!("../assets/hero-right-3.png")),
                ],
                [
                    picture(include_bytes!("../assets/hero-up-0.png")),
                    picture(include_bytes!("../assets/hero-up-1.png")),
                    picture(include_bytes!("../assets/hero-up-2.png")),
                    picture(include_bytes!("../assets/hero-up-3.png")),
                ],
            ],
        }
    }
}

#[derive(Default)]
struct Runtime {
    pictures: Pictures,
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
    const DESCRIPTION: &'static str = "A shared field. Walk with arrows or WASD.";
    const ICON: &'static str = "icons/map.svg";
    const TINT: Tint = Tint::Lime;
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Session];
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.runtime.touch = window.touch();
        self.runtime.status = "Connecting to Town…".into();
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
        self.runtime.status = reason;
        cx.notify();
    }
    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let old = &self.runtime.session;
        let identity_changed = old.account != session.account
            || old.chain_id != session.chain_id
            || old.signer != session.signer;
        if identity_changed {
            self.close_watch();
            self.runtime.controller = None;
            self.runtime.poses.clear();
            self.runtime.failed = false;
        }
        self.runtime.session = session;
        if !self.runtime.session.connected {
            if let Some(c) = &mut self.runtime.controller {
                c.reopening();
            }
            self.runtime.sends.clear();
            Self::bump(&mut self.runtime.send_epoch);
            self.invalidate_frames();
            self.runtime.status = "Reconnecting…".into();
        } else {
            self.open_watch(cx);
        }
        cx.notify();
    }
    fn open_watch(&mut self, cx: &mut Context<Self>) {
        if self.runtime.watch.is_some()
            || self.runtime.failed
            || self.runtime.touch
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
            && !self.runtime.touch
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
                    if !this.runtime.visible || this.runtime.touch {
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
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.touch || !self.runtime.visible {
            return;
        }
        let Some(at) = window.event_at() else {
            return;
        };
        let at = at.as_micros().min(u64::MAX as u128) as u64;
        self.runtime.last_at = self.runtime.last_at.max(at);
        let m = event.keystroke.modifiers;
        let shortcut = m.control || m.alt || m.platform;
        let send = self.runtime.controller.as_mut().map(|c| {
            if shortcut {
                c.release_all(at)
            } else {
                c.press(&event.keystroke.key, event.is_held, at)
            }
        });
        self.input_result(send, at, window, cx);
    }
    fn key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.runtime.touch {
            return;
        }
        let Some(at) = window.event_at() else {
            return;
        };
        let at = at.as_micros().min(u64::MAX as u128) as u64;
        self.runtime.last_at = self.runtime.last_at.max(at);
        let send = self
            .runtime
            .controller
            .as_mut()
            .map(|c| c.release(&event.keystroke.key, at));
        self.input_result(send, at, window, cx);
    }
    fn modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = event.modifiers;
        if !(m.control || m.alt || m.platform) {
            return;
        }
        let Some(at) = window.event_at() else {
            return;
        };
        let at = at.as_micros().min(u64::MAX as u128) as u64;
        self.runtime.last_at = self.runtime.last_at.max(at);
        let send = self.runtime.controller.as_mut().map(|c| c.release_all(at));
        self.input_result(send, at, window, cx);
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
        cx.notify();
    }
}
fn pixels(units: i64) -> f32 {
    (units as f64 / model::UNITS_PER_PIXEL as f64) as f32
}
fn camera(viewport: f32, world: f32, focus: f32) -> f32 {
    if viewport >= world {
        (world - viewport) / 2.
    } else {
        (focus - viewport / 2.).clamp(0., world - viewport)
    }
}
fn direction(face: Facing) -> usize {
    match face {
        Facing::Down => 0,
        Facing::Left => 1,
        Facing::Right => 2,
        Facing::Up => 3,
    }
}
impl Render for Town {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.runtime.touch != window.touch() {
            self.runtime.touch = window.touch();
            if self.runtime.touch {
                self.close_watch();
            } else {
                self.runtime.failed = false;
                self.open_watch(cx);
            }
        }
        if self.runtime.touch {
            self.cancel_frame(window);
            let theme = *cx.global::<Theme>();
            return div()
                .size_full()
                .flex()
                .flex_col()
                .justify_center()
                .bg(theme.background)
                .text_color(theme.foreground)
                .child(design::empty_state(
                    "town-desktop-only",
                    "monitor",
                    "Desktop only · 데스크톱 전용",
                    "Town walks with the arrow keys or WASD, so it opens on a computer.",
                    &design::ladder(true),
                    &theme,
                ))
                .into_any_element();
        }
        self.frames(window, cx);
        let local = self.runtime.session.account;
        let focus = self
            .runtime
            .poses
            .iter()
            .find(|(a, _)| Some(*a) == local)
            .map(|(_, p)| p.position)
            .unwrap_or(Position::SPAWN);
        let viewport = window.viewport_size();
        let x = camera(f32::from(viewport.width), WORLD_WIDTH, pixels(focus.x));
        let y = camera(f32::from(viewport.height), WORLD_HEIGHT, pixels(focus.y));
        let mut ground = div()
            .id("town-world")
            .absolute()
            .left(px(-x))
            .top(px(-y))
            .w(px(WORLD_WIDTH))
            .h(px(WORLD_HEIGHT))
            .overflow_hidden()
            .child(
                img(self.runtime.pictures.grass.clone())
                    .id("town-ground")
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(WORLD_WIDTH))
                    .h(px(WORLD_HEIGHT)),
            );
        // Feet order gives peers consistent overlap. Account is the stable tie.
        let mut poses = self.runtime.poses.clone();
        poses.sort_by_key(|(a, p)| (p.position.y, *a));
        for (player, (account, pose)) in
            keyed(poses, |(account, _)| format!("town-player-{account}"))
        {
            let mine = Some(account) == local;
            let label = if mine {
                format!("You · #{account}")
            } else {
                format!("#{account}")
            };
            let id = if mine {
                "town-hero".to_string()
            } else {
                format!("town-peer-{account}")
            };
            ground = ground.child(
                div()
                    .id(player)
                    .absolute()
                    .left(px((pixels(pose.position.x) - HERO_SIZE / 2.).round()))
                    .top(px((pixels(pose.position.y) - HERO_SIZE * FOOT_LINE).round()))
                    .w(px(HERO_SIZE))
                    .h(px(HERO_SIZE))
                    .child(
                        img(self.runtime.pictures.hero[direction(pose.facing)]
                            [pose.frame as usize]
                            .clone())
                        .id(id)
                        .role(Role::Image)
                        .aria_label(label.clone())
                        .size(px(HERO_SIZE)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(-16.))
                            .w(px(HERO_SIZE))
                            .text_center()
                            .text_size(px(12.))
                            .text_color(rgb(0xffffff))
                            .child(label),
                    ),
            );
        }
        let scene = div()
            .id("town-scene")
            .role(Role::Group)
            .relative()
            .size_full()
            .overflow_hidden()
            .focusable()
            .tab_stop(true)
            .aria_label("Town. Arrow keys or WASD walk. Click the field to use the keyboard.")
            .consumes_keys(WALK_KEYS)
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_click(|_, window, _| window.focus("town-scene"))
            .child(ground);
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(false);
        let retry = cx.listener(|this: &mut Town, _: &ClickEvent, _, cx| this.retry(cx));
        let status = div()
            .id("town-status")
            .absolute()
            .top(design::space::MD)
            .left(design::space::MD)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::MD)
            .py(design::space::SM)
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .text_color(theme.foreground)
            .text_type(ladder.caption)
            .child(self.runtime.status.clone())
            .when(self.runtime.failed, |status| {
                status.child(
                    design::button("town-retry", "Reconnect", &ladder, &theme, retry)
                        .kind(design::Kind::Outline)
                        .small(),
                )
            });
        div()
            .id("town")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x1d2a14))
            .child(scene)
            .child(status)
            .into_any_element()
    }
}
export_view!(Town);
#[cfg(test)]
mod tests;
