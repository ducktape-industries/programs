mod older_host;

use crate::context::Callback;
use crate::web::PageSocket;
use crate::{
    App, Context, Entity, Host, IntoElement, Lowering, Theme, View, executor, px, slots, wire,
};
use older_host::OlderHost;

pub(crate) struct Driver<V: View> {
    pub(crate) app: App,
    pub(crate) entity: Entity<V>,
    pub(crate) last_root: Option<wire::Node>,
    pub(crate) busy: bool,
    pub(crate) looks: u64,
    pub(crate) spent: Spent,
    older_host: OlderHost,
    pane: Pane,
    drew_unseen: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Drawn,
    Rests,
    Returns,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Spent {
    pub render: std::time::Duration,
    pub lower: std::time::Duration,
    pub diff: std::time::Duration,
    pub lowered: usize,
}

#[cfg(not(target_arch = "wasm32"))]
type Clock = std::time::Instant;
#[cfg(target_arch = "wasm32")]
struct Clock;
#[cfg(target_arch = "wasm32")]
impl Clock {
    fn now() -> Self {
        Clock
    }
    fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}
impl<V: View> Drop for Driver<V> {
    fn drop(&mut self) {
        self.app.inner.alive.set(false);
        self.app.inner.tasks.borrow_mut().clear();
    }
}
impl<V: View> Default for Driver<V> {
    fn default() -> Self {
        Self::new()
    }
}
fn is_by_hand(event: &wire::Event) -> bool {
    match event {
        wire::Event::Text { change, .. } => change.edit.is_some(),
        wire::Event::Message(_)
        | wire::Event::Click { .. }
        | wire::Event::AuxClick { .. }
        | wire::Event::KeyDown { .. }
        | wire::Event::Select { .. }
        | wire::Event::FileDrop { .. }
        | wire::Event::A11yAction { .. } => true,
        _ => false,
    }
}

impl<V: View> Driver<V> {
    pub fn new() -> Self {
        Self::initialize_in(App::for_driver(), None)
    }
    pub(crate) fn initialize_in(app: App, restored: Option<V>) -> Self {
        Self::dressed_in(app, restored, |_| {})
    }
    pub(crate) fn dressed_in(mut app: App, restored: Option<V>, dress: fn(&mut V)) -> Self {
        let entity = Entity::reserve(&app);
        #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
        app.inner
            .root
            .set(Some((entity.id, encode_snapshot_for_notify_check::<V>)));
        let hears_the_app = V::CAPABILITIES.contains(&crate::methods::Capability::Host);
        app.inner.host.tells_sessions(hears_the_app);
        app.update(|app| {
            let mut window = app.window();
            let mut cx = Context {
                app,
                entity: entity.clone(),
            };
            let mut value = match restored {
                Some(value) => value,
                None => V::new(&mut window, &mut cx),
            };
            dress(&mut value);
            value.attach(&mut window, &mut cx);
            *entity.held.value.borrow_mut() = Some(value);
        });
        let keeps_closed = V::CAPABILITIES.contains(&crate::methods::Capability::Store);
        Self {
            app,
            entity,
            last_root: None,
            busy: false,
            looks: 0,
            spent: Spent::default(),
            older_host: OlderHost::new(keeps_closed),
            pane: Pane::Drawn,
            drew_unseen: false,
        }
    }
    pub fn entity(&self) -> Entity<V> {
        self.entity.clone()
    }
    pub fn host(&self) -> Host {
        self.app.host()
    }
    pub(crate) fn app_mut(&mut self) -> &mut App {
        &mut self.app
    }
    pub(crate) fn tick_with<R>(
        &mut self,
        events: Vec<wire::Event>,
        send: impl FnOnce(&wire::Frame) -> R,
    ) -> R {
        let frame = self.tick_wire(events);
        let sent = send(&frame);
        self.put_back(frame);
        sent
    }

    fn put_back(&mut self, frame: wire::Frame) {
        let mut patches = frame.patches;
        if let Some(root) = frame.root {
            crate::memo::sent_whole(self.last_root.insert(root));
        } else if !patches.is_empty() {
            let kept = self
                .last_root
                .as_mut()
                .expect("a patch frame has a tree to patch");
            crate::memo::sent(kept, &mut patches);
            put_back(kept, patches);
        }
    }

    fn tick_wire(&mut self, events: Vec<wire::Event>) -> wire::Frame {
        self.busy = false;
        executor::begin_tick(&mut self.app.inner.tasks.borrow_mut());
        self.app.inner.by_hand.set(events.iter().any(is_by_hand));
        self.settle();
        for event in events {
            if let Some(callback) = self.dispatch(event) {
                let mut window = self.app.window();
                self.entity
                    .update_in_window(&mut self.app, &mut window, |v, w, cx| {
                        callback(v, w, cx);
                    });
                self.settle();
            }
        }
        self.busy |= self.app.settle_once_every_answer_is_heard();
        let host = self.app.host();
        if host.wants_hosted() {
            let asked = host.ask::<crate::methods::HostMethods>(());
            let learning = host.clone();
            self.app
                .spawn(async move |_| {
                    if let Ok(hosted) = asked.await {
                        learning.learn(hosted);
                    }
                })
                .detach();
        }
        self.older_host.heard(&self.app, &host.lacked());
        if self.older_host.draws_anew() {
            self.app.inner.memos.borrow_mut().forget();
            self.app.notify();
        }
        self.frame()
    }

    fn dispatch(&mut self, event: wire::Event) -> Option<Callback<V>> {
        match event {
            wire::Event::Message(handler) => self.route(handler, &()),
            wire::Event::PressCancel { handler } => self.route(handler, &()),
            wire::Event::Click { handler, event } | wire::Event::AuxClick { handler, event } => {
                self.route(handler, &gpui::ClickEvent::from(event))
            }
            wire::Event::MouseDown { handler, event, .. } => {
                self.route(handler, &event.into_gpui())
            }
            wire::Event::MouseUp { handler, event, .. } => self.route(handler, &event.into_gpui()),
            wire::Event::MouseDownOut { handler, event } => self.route(handler, &event.into_gpui()),
            wire::Event::MouseUpOut { handler, event } => self.route(handler, &event.into_gpui()),
            wire::Event::MousePressure { handler, event, .. } => {
                self.route(handler, &event.into_gpui())
            }
            wire::Event::MouseMove { handler, event, .. } => {
                self.route(handler, &event.into_gpui())
            }
            wire::Event::MouseExit { handler, event, .. } => {
                self.route(handler, &event.into_gpui())
            }
            wire::Event::ScrollWheel { handler, event, .. } => {
                self.route(handler, &event.into_gpui())
            }
            wire::Event::Pinch { handler, event, .. } => self.route(handler, &event.into_gpui()),
            wire::Event::KeyDown { handler, event, .. } => {
                let at = std::time::Duration::from_micros(event.at_micros);
                self.app.inner.event_at.set(Some(at));
                self.app.inner.key_from_inside.set(event.inside);
                let callback = self.route(handler, &event.into_gpui());
                self.app.inner.key_from_inside.set(false);
                self.app.inner.event_at.set(None);
                callback
            }
            wire::Event::KeyUp { handler, event, .. } => {
                let at = std::time::Duration::from_micros(event.at_micros);
                self.app.inner.event_at.set(Some(at));
                let callback = self.route(handler, &event.into_gpui());
                self.app.inner.event_at.set(None);
                callback
            }
            wire::Event::ModifiersChanged { handler, event } => {
                let at = std::time::Duration::from_micros(event.at_micros);
                self.app.inner.event_at.set(Some(at));
                let callback = self.route(handler, &event.into_gpui());
                self.app.inner.event_at.set(None);
                callback
            }
            wire::Event::Hover { handler, hovered } => self.route(handler, &hovered),
            wire::Event::Back { handler } => self.route(handler, &crate::BackEvent),
            wire::Event::FileDropExit { handler } => {
                self.route(handler, &gpui::FileDropEvent::Exited)
            }
            wire::Event::FileDrop { handler, files } => self.route(handler, &files),
            wire::Event::RichTextHover { handler, event } => self.route(handler, &event),
            wire::Event::ListScroll { handler, event } => self.route(handler, &event),
            wire::Event::ListRequest { handler, request } => self.route(handler, &request),
            wire::Event::TooltipRequest {
                request,
                character_index,
            } => {
                self.tooltip(request, character_index);
                None
            }
            wire::Event::Select { handler, index } => self.route(handler, &index),
            wire::Event::Bounds {
                handler,
                x,
                y,
                width,
                height,
            } => {
                let origin = gpui::point(px(x), px(y));
                let bounds = gpui::Bounds::new(origin, gpui::size(px(width), px(height)));
                self.route(handler, &bounds)
            }
            wire::Event::Drag { handler, dx, dy } => {
                self.route(handler, &(px(dx as f32), px(dy as f32)))
            }
            wire::Event::Text { handler, change } => self.route(handler, &change),
            wire::Event::ScrollOffset {
                handler,
                x,
                y,
                relative_x,
                relative_y,
            } => self.route(handler, &(x, y, relative_x, relative_y)),
            wire::Event::UniformListRange {
                path,
                route,
                start,
                end,
                item_height,
            } => {
                if self.app.inner.uniform_lists.request_range(
                    path,
                    route,
                    start as usize,
                    end as usize,
                    item_height,
                ) {
                    self.app.notify();
                }
                None
            }
            wire::Event::UniformListState {
                path,
                route,
                top_index,
                scrollable,
                scrolled_to_end,
            } => {
                self.app.inner.uniform_lists.update_state(
                    &path,
                    route,
                    top_index as usize,
                    scrollable,
                    scrolled_to_end,
                );
                None
            }
            wire::Event::Theme {
                dark,
                colours,
                strong,
            } => {
                self.app
                    .set_global(Theme::from_host(dark, &colours, strong));
                self.told_of_its_window();
                None
            }
            wire::Event::Pointer { touch } => {
                if self.app.inner.touch.replace(touch) != touch {
                    self.app.inner.memos.borrow_mut().forget();
                    self.told_of_its_window();
                }
                None
            }
            wire::Event::Viewport { width, height, rem } => {
                let side = |v: f32| px(if v.is_finite() { v.max(0.) } else { 0. });
                let viewport = gpui::size(side(width), side(height));
                let rem_is_a_size = rem.is_finite() && rem > 0.;
                let rem = px(if rem_is_a_size {
                    rem
                } else {
                    crate::design::ROOT as f32
                });
                self.app.inner.viewport.set(viewport);
                if self.app.inner.rem.replace(rem) != rem {
                    self.app.inner.memos.borrow_mut().forget();
                    self.told_of_its_window();
                }
                None
            }
            wire::Event::Offset { minutes } => {
                crate::design::set_utc_offset(minutes);
                self.app.inner.memos.borrow_mut().forget();
                self.told_of_its_window();
                None
            }
            wire::Event::Response { id, result, done } => {
                self.app.host().fulfill(id, result, done);
                self.settle();
                None
            }
            wire::Event::Resync => {
                self.last_root = None;
                slots::clear_pictures(&self.app.inner.slots);
                self.app.inner.memos.borrow_mut().forget();
                self.app.notify();
                None
            }
            wire::Event::A11yAction { handler, data } => self.route(handler, &data),
            wire::Event::Web { handler, state } => self.route(handler, &state),
            wire::Event::WebSocket {
                handler,
                socket,
                event,
                at_micros,
            } => {
                let at = std::time::Duration::from_micros(at_micros);
                self.app.inner.event_at.set(Some(at));
                let callback = self.route(handler, &PageSocket { socket, event });
                self.app.inner.event_at.set(None);
                callback
            }
            wire::Event::WebOpen { handler, url } => self.route(handler, &url),
            wire::Event::FrameAsked {
                handler,
                ask,
                kind,
                body,
            } => self.route(handler, &crate::FrameAsked { ask, kind, body }),
            wire::Event::FrameStopped { handler, fault } => {
                self.route(handler, &crate::FrameStopped { fault })
            }
            wire::Event::Keys { command } => {
                self.app.inner.command_keys.set(Some(command));
                None
            }
            wire::Event::Locale { tags } => {
                self.app.inner.locale.replace(tags);
                self.app.inner.memos.borrow_mut().forget();
                self.told_of_its_window();
                None
            }
            wire::Event::Drawn { drawn } => {
                self.pane = match (drawn, self.pane) {
                    (false, _) => Pane::Rests,
                    (true, Pane::Drawn) => Pane::Drawn,
                    (true, Pane::Rests | Pane::Returns) => Pane::Returns,
                };
                None
            }
            wire::Event::Media { handler, state } => self.route(handler, &state),
            wire::Event::Level {
                handler,
                level: loudest,
                at_ms,
            } => self.route(handler, &crate::Level { loudest, at_ms }),
            wire::Event::AnimationFrame {
                elapsed_micros,
                requests_through,
                at_micros,
            } => {
                let frame = crate::AnimationFrame {
                    at: std::time::Duration::from_micros(at_micros),
                    elapsed: std::time::Duration::from_micros(elapsed_micros),
                };
                self.animation_frame(frame, requests_through);
                None
            }
            wire::Event::Unknown { .. } => None,
        }
    }

    fn told_of_its_window(&mut self) {
        let root = self.entity.id;
        self.app.update(|app| app.notified(root));
    }

    fn tooltip(&mut self, request: u32, character_index: Option<u32>) {
        let slots = self.app.inner.slots.clone();
        let mut window = self.app.window();
        let built = slots::build_tooltip(
            &slots,
            request,
            character_index.map(|index| index as usize),
            &mut window,
            &mut self.app,
        );
        if let Some(content) = built {
            self.app.inner.drawing.begin();
            let content = content.map(|view| {
                Box::new(Lowering::within_tooltip(&mut window, &mut self.app, request).lower(view))
            });
            self.app.inner.drawing.end();
            slots::tooltip_response(
                &slots,
                wire::TooltipResponse {
                    request,
                    character_index,
                    content,
                },
            );
        }
    }

    fn resized(&mut self) -> Vec<wire::Patch> {
        let inner = self.app.inner.clone();
        let size = inner.viewport.get();
        if !inner.measured.moves_to(size) {
            return Vec::new();
        }
        let row = crate::design::size::ROW.to_pixels(inner.rem.get());
        let drawn = self.last_root.is_some();
        let stands = drawn
            && inner.measured.answers_stand(size)
            && inner.uniform_lists.cover(size.height, row);
        if !stands {
            self.told_of_its_window();
        }
        if inner.dirty.get() {
            inner.memos.borrow_mut().resized(size);
            return Vec::new();
        }
        let moved = inner.measured.moved(size, &inner);
        match &mut self.last_root {
            Some(root) if !moved.is_empty() => {
                let (patches, looked) = crate::measured::put(&moved, root);
                self.looks += looked;
                patches
            }
            _ => Vec::new(),
        }
    }

    fn frame(&mut self) -> wire::Frame {
        let unseen = self.app.inner.draws_unseen.get();
        let drew_unseen = std::mem::replace(&mut self.drew_unseen, unseen);
        let draws = self.pane != Pane::Rests || unseen || drew_unseen || self.last_root.is_none();
        let mut patches = match draws {
            true => self.resized(),
            false => Vec::new(),
        };
        let render = draws && (self.app.inner.dirty.replace(false) || self.last_root.is_none());
        self.app.inner.still.set(self.pane != Pane::Drawn);
        let mut root = render.then(|| self.render_root());
        self.app.inner.still.set(false);
        if self.pane == Pane::Returns {
            self.pane = Pane::Drawn;
        }
        let hits = std::mem::take(&mut self.app.inner.memos.borrow_mut().hits);
        let behind = match hits.is_empty() {
            true => None,
            false => self.last_root.as_ref(),
        };
        crate::window::send_widgets(
            &self.app.inner.slots,
            root.as_ref().or(self.last_root.as_ref()),
            behind,
            draws,
        );
        self.busy |= (draws && self.app.inner.dirty.get())
            || executor::ready(&self.app.inner.tasks.borrow());
        let checks = self.app.inner.drawing.checks();
        let mut lost = false;
        let unchanged = match (&mut root, &mut self.last_root) {
            (None, _) => patches.is_empty(),
            (Some(root), Some(last)) => {
                let started = Clock::now();
                match hits.is_empty() {
                    true => patches = wire::diff_taking(last, root),
                    false => match crate::memo::keeping(last, root, &hits, checks) {
                        Some(kept) => patches = kept,
                        None => lost = true,
                    },
                }
                self.spent.diff += started.elapsed();
                patches.is_empty()
            }
            (Some(_), None) => {
                assert!(
                    !checks || hits.is_empty(),
                    "memos kept with no last tree to keep them from"
                );
                lost = !hits.is_empty();
                false
            }
        };
        if lost {
            root = None;
            patches.clear();
            self.last_root = None;
            slots::clear_pictures(&self.app.inner.slots);
            self.app.inner.memos.borrow_mut().forget();
            self.app.notify();
            self.busy = true;
        }
        let unchanged = unchanged || lost;
        match root.take() {
            Some(tree) if !unchanged => root = self.keep(tree, &mut patches),
            Some(tree) => self.last_root = Some(tree),
            None => {}
        }
        let host = self.app.host();
        let requests = host.drain_outbox();
        let cancels = host.drain_cancels();
        let mut tooltip_responses = slots::take_tooltip_responses(&self.app.inner.slots);
        wire::Frame {
            styles: self.styles(root.as_mut(), &mut tooltip_responses),
            tooltip_responses,
            root,
            patches,
            requests,
            cancels,
            unchanged,
            busy: self.busy,
            animation_frame: self
                .app
                .inner
                .animation_frames
                .borrow()
                .last()
                .map(|(id, _)| *id),
        }
    }

    fn styles(
        &mut self,
        whole: Option<&mut wire::Node>,
        tooltips: &mut [wire::TooltipResponse],
    ) -> Vec<wire::Style> {
        let mut styles = self.app.inner.styles.borrow_mut();
        if let Some(root) = whole {
            let mut memos = self.app.inner.memos.borrow_mut();
            styles.retain(|visit| {
                let contents = tooltips
                    .iter_mut()
                    .filter_map(|response| response.content.as_deref_mut());
                for tree in std::iter::once(root).chain(contents) {
                    tree.for_each_mut(&mut |node| node.styles_mut(visit));
                }
                for entry in memos.entries.values_mut() {
                    entry.shell.for_each_mut(&mut |node| node.styles_mut(visit));
                }
                self.app.inner.measured.styles_mut(visit);
            });
        }
        styles.unsent()
    }

    fn render_root(&mut self) -> wire::Node {
        let renders = &self.app.inner.renders;
        renders.set(renders.get() + 1);
        slots::begin_frame(&self.app.inner.slots);
        self.app.inner.memos.borrow_mut().begin_frame();
        self.app.inner.uniform_lists.begin_frame();
        self.app.inner.measured.open();
        let (entity, spent, older_host) = (&self.entity, &mut self.spent, &self.older_host);
        let draws_older_host = older_host.draws();
        #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
        let undrawn = entity.read(|view| encode_snapshot_for_notify_check::<V>(view));
        self.app.inner.drawing.begin();
        let root = self.app.update(|app| {
            let mut window = app.window();
            let started = Clock::now();
            let element = {
                let mut cx = Context {
                    app,
                    entity: entity.clone(),
                };
                let mut view = entity.held.value.borrow_mut();
                view.as_mut()
                    .expect("entity initialized")
                    .render(&mut window, &mut cx)
                    .into_any_element()
            };
            let element = match draws_older_host {
                true => older_host.above(element, app.global::<Theme>(), app.inner.touch.get()),
                false => element,
            };
            spent.render += started.elapsed();
            let started = Clock::now();
            let mut lowering = Lowering::new(&mut window, app);
            let mut root = lowering.entity(entity.id, |lowering| lowering.lower_element(element));
            if draws_older_host {
                back_at_the_root(&mut root);
            }
            if let Some(back) = lowering.child_back() {
                back_of_a_child_at_the_root(&mut root, back);
            }
            spent.lowered += lowering.lowered();
            spent.lower += started.elapsed();
            root
        });
        self.app.inner.drawing.end();
        #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
        entity.read(|view| {
            assert!(
                undrawn == encode_snapshot_for_notify_check::<V>(view),
                "drawing the view changed its state: a render only reads it"
            );
        });
        slots::end_frame(&self.app.inner.slots);
        let (measured, size) = (&self.app.inner.measured, self.app.inner.viewport.get());
        measured.built(size, measured.close());
        self.app.inner.memos.borrow_mut().end_frame();
        self.app.inner.uniform_lists.end_frame();
        root
    }

    fn keep(&mut self, mut tree: wire::Node, patches: &mut Vec<wire::Patch>) -> Option<wire::Node> {
        let only_props = patches
            .iter()
            .all(|patch| matches!(patch, wire::Patch::Props { .. }));
        let carried = || -> usize {
            patches
                .iter()
                .map(|patch| match patch {
                    wire::Patch::Replace { node, .. } | wire::Patch::Insert { node, .. } => {
                        node.count()
                    }
                    _ => 1,
                })
                .sum()
        };
        let nodes = || -> usize {
            let taken: usize = patches
                .iter()
                .map(|patch| match patch {
                    wire::Patch::Replace { node, .. } | wire::Patch::Insert { node, .. } => {
                        node.count() - 1
                    }
                    _ => 0,
                })
                .sum();
            tree.count() + taken
        };
        if !only_props && carried() >= nodes() {
            put_back(&mut tree, std::mem::take(patches));
        }
        match patches.is_empty() {
            true => {
                self.last_root = None;
                Some(tree)
            }
            false => {
                self.last_root = Some(tree);
                None
            }
        }
    }

    fn route<E: 'static>(&mut self, handler: u32, event: &E) -> Option<Callback<V>> {
        let slots = self.app.inner.slots.clone();
        let mut window = self.app.window();
        self.app.update(|app| {
            slots::run_route(&slots, handler, event, &mut window, app);
        });
        None
    }

    fn animation_frame(&mut self, frame: crate::AnimationFrame, requests_through: u64) {
        let answered = {
            let mut standing = self.app.inner.animation_frames.borrow_mut();
            let (answered, later): (Vec<_>, Vec<_>) = std::mem::take(&mut *standing)
                .into_iter()
                .partition(|(id, _)| *id <= requests_through);
            *standing = later;
            answered
        };
        self.app.inner.event_at.set(Some(frame.at));
        for (_, callback) in answered {
            let mut window = self.app.window();
            callback(&frame, &mut window, &mut self.app);
        }
        self.app.inner.event_at.set(None);
    }

    fn settle(&mut self) {
        self.busy |= self.app.settle();
    }
}

fn back_at_the_root(root: &mut wire::Node) {
    let Some(back) = root
        .children_mut()
        .get_mut(1)
        .and_then(|frame| frame.children_mut().first_mut())
        .and_then(wire::Node::interactivity_mut)
        .and_then(|interactivity| interactivity.on_back.take())
    else {
        return;
    };
    if let wire::Node::Container(wire::ContainerNode { interactivity, .. }) = root {
        interactivity.get_or_insert_default().on_back = Some(back);
    }
}

fn back_of_a_child_at_the_root(root: &mut wire::Node, back: u32) {
    if let wire::Node::Container(wire::ContainerNode { interactivity, .. }) = root {
        interactivity.get_or_insert_default().on_back = Some(back);
    }
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
fn encode_snapshot_for_notify_check<V: View>(view: &dyn std::any::Any) -> Vec<u8> {
    wire::try_encode(view.downcast_ref::<V>().expect("the root view")).unwrap_or_default()
}

pub(crate) fn put_back(new: &mut wire::Node, patches: Vec<wire::Patch>) {
    for patch in patches {
        let (path, index, node) = match patch {
            wire::Patch::Replace { path, node } => (path, None, node),
            wire::Patch::Insert { path, index, node } => (path, Some(index), node),
            wire::Patch::Props { .. } | wire::Patch::Remove { .. } | wire::Patch::Move { .. } => {
                continue;
            }
        };
        let mut target = &mut *new;
        for index in path {
            target = &mut target.children_mut()[index as usize];
        }
        match index {
            Some(index) => target.children_mut()[index as usize] = node,
            None => *target = node,
        }
    }
}
