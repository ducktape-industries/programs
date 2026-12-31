mod older_host;
mod window;

use crate::context::Callback;
use crate::host::Press;
use crate::kept_rows::SentRows;
use crate::memo::MemoId;
use crate::scopes::{Due, Hit, Path, Place, ScopeId};
use crate::web::PageSocket;
use crate::window::Tree;
use crate::{
    App, Context, Entity, Host, IntoElement, Lowering, Theme, View, executor, px, slots, wire,
};
use older_host::OlderHost;
use std::collections::HashMap;
use std::rc::Rc;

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
    // What the view's own root does on Back, where no child entity answers it.
    own_back: Option<u32>,
    // Whether the last draw was of a pane nobody saw, which a debug build draws again as it was.
    drew_still: bool,
    // Whether the last frame was an empty tree, since the view waits for its words.
    waits: bool,
}

/// A scope lowered: where it stands, the path the node there had, the node it has now, and what in
/// it was kept, each by its path from the scope's place on.
struct Lowered {
    place: Rc<Place>,
    path: Path,
    node: wire::Node,
    hits: Vec<Hit>,
}

/// A part of the tree a frame lowered anew, by the way to it, with what stood there before.
struct Part {
    at: Vec<u32>,
    place: Rc<Place>,
    was: wire::Node,
    hits: Vec<Hit>,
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
fn is_a_press(event: &wire::Event) -> bool {
    match event {
        wire::Event::Text { .. } => false,
        wire::Event::MouseDown { .. } | wire::Event::MouseUp { .. } => true,
        event => is_by_hand(event),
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
        app.inner.host.declares(V::CAPABILITIES);
        app.inner.least_width.set(V::MIN_WINDOW_WIDTH);
        app.inner.declares.set(Some(V::SHORTCUTS));
        app.inner.pack.set(V::PACK);
        app.inner
            .asks_its_network
            .set(crate::Manifested::of_view::<V>().asks_its_network);
        app.inner.speech.borrow().speak();
        app.update_unheard(|app| {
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
        let keeps_closed = (crate::Manifested::of_view::<V>())
            .declares()
            .any(|capability| capability == crate::methods::Capability::Store);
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
            own_back: None,
            drew_still: false,
            waits: false,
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
        let renders = self.app.renders();
        let frame = self.tick_wire(events);
        let sent = send(&frame);
        self.put_back(frame);
        let drew = self.app.renders() > renders;
        if drew & self.app.inner.drawing.checks() & self.last_root.is_some() {
            self.checks_what_it_kept();
        }
        sent
    }

    fn put_back(&mut self, frame: wire::Frame) {
        if self.waits {
            return;
        }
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
        let is_by_hand = events.iter().any(is_by_hand);
        self.app.inner.by_hand.set(is_by_hand);
        if is_by_hand {
            self.app.host().asks_what_waits();
        }
        self.app.inner.speech.borrow().speak();
        let events = window::hear(&mut self.app, self.entity.id, events);
        self.settle();
        for event in events {
            let press = is_a_press(&event).then(Press::default);
            let host = self.app.host();
            if let Some(callback) = host.under(press.clone(), || self.dispatch(event)) {
                let mut window = self.app.window();
                host.under(press, || {
                    self.entity
                        .update_in_window(&mut self.app, &mut window, |v, w, cx| {
                            callback(v, w, cx);
                        });
                });
                self.settle();
            }
        }
        self.busy |= self.app.settle_once_every_answer_is_heard();
        let host = self.app.host();
        self.older_host.heard(&self.app, &host.lacked());
        let older_line_moved = self.older_host.draws_anew();
        let level_came = host.level_came();
        if older_line_moved | level_came {
            self.app.inner.forget_kept();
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
                self.app.inner.typing.set(event.typing);
                let callback = self.route(handler, &event.into_gpui());
                self.app.inner.key_from_inside.set(false);
                self.app.inner.typing.set(false);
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
            wire::Event::FocusWithin { handler, within } => self.route(handler, &within),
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
            wire::Event::Response { id, result, done } => {
                self.app.host().fulfill(id, result, done);
                self.settle();
                None
            }
            wire::Event::Resync => {
                self.last_root = None;
                slots::clear_pictures(&self.app.inner.slots);
                self.app.inner.lists.are_unsent();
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
            wire::Event::FrameAsked {
                handler,
                ask,
                kind,
                body,
            } => self.route(handler, &crate::FrameAsked { ask, kind, body }),
            wire::Event::FrameStopped { handler, fault } => {
                self.route(handler, &crate::FrameStopped { fault })
            }
            wire::Event::Drawn { drawn } => {
                self.pane = match (drawn, self.pane) {
                    (false, _) => Pane::Rests,
                    (true, Pane::Drawn) => Pane::Drawn,
                    (true, Pane::Rests | Pane::Returns) => Pane::Returns,
                };
                self.app.pane_is_drawn(drawn);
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
            wire::Event::Theme { .. }
            | wire::Event::RetiredWebOpen { .. }
            | wire::Event::InCard
            | wire::Event::Pointer { .. }
            | wire::Event::Viewport { .. }
            | wire::Event::Offset { .. }
            | wire::Event::Locale { .. }
            | wire::Event::Keys { .. }
            | wire::Event::Unknown { .. } => None,
        }
    }

    fn told_of_its_window(&mut self) {
        let root = self.entity.id;
        self.app.update(|app| app.draws_another_size(root));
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
        let answers_stand = || {
            let scopes = inner.scopes.borrow();
            scopes.reads().all(|read| read.answer_stands_at(size))
        };
        let stands = drawn
            && answers_stand()
            && inner.uniform_lists.cover(size.height, row)
            && inner.lists.stand_at(size);
        if !stands {
            self.told_of_its_window();
        }
        if inner.dirty.get() {
            let listed = inner.lists.resized(size);
            inner.scopes.borrow_mut().resized(size, listed);
            return Vec::new();
        }
        let moved = crate::measured::moved(inner.scopes.borrow().reads(), size, &inner);
        match &mut self.last_root {
            Some(root) if !moved.is_empty() => {
                let (patches, looked) = crate::measured::put(&moved, root);
                self.looks += looked;
                patches
            }
            _ => Vec::new(),
        }
    }

    fn asks_what_its_host_answers(&mut self) -> bool {
        let host = self.app.host();
        if !host.wants_hosted() {
            return false;
        }
        let asked = host.ask::<crate::methods::HostMethods>(());
        self.app
            .spawn(async move |_| {
                if let Ok(hosted) = asked.await {
                    host.learn(hosted);
                }
            })
            .detach();
        true
    }

    fn frame(&mut self) -> wire::Frame {
        let inner = self.app.inner.clone();
        let unseen = inner.draws_unseen.get();
        let drew_unseen = std::mem::replace(&mut self.drew_unseen, unseen);
        let is_first = self.last_root.is_none();
        self.waits = is_first && self.app.waits_for_its_words();
        let draws = !self.waits && (self.pane != Pane::Rests || unseen || drew_unseen || is_first);
        let mut patches = match draws {
            true => self.resized(),
            false => Vec::new(),
        };
        inner.still.set(self.pane != Pane::Drawn);
        let drawn = match draws && (inner.dirty.replace(false) || is_first) {
            true => self.draw(),
            false => Some(Vec::new()),
        };
        self.drew_still = inner.still.replace(false);
        if self.pane == Pane::Returns {
            self.pane = Pane::Drawn;
        }
        let lists = inner.lists.take_sent();
        let mut lost = drawn.is_none();
        let mut parts = drawn.unwrap_or_default();
        let is_whole = is_first || parts.iter().any(|part| part.at.is_empty());
        if self.says_back() & !is_whole {
            let root = self.last_root.as_mut().expect("a tree with parts");
            patches.push(wire::Patch::Props {
                path: Vec::new(),
                node: crate::memo::shell(root),
            });
        }
        self.tell_widgets(&parts, &lists, draws);
        self.app.asks_for_what_it_said();
        let asked = self.asks_what_its_host_answers();
        if self.app.keeps_time(self.pane != Pane::Rests) | asked {
            self.settle();
        }
        self.busy |=
            (draws && inner.dirty.get()) || executor::ready(&self.app.inner.tasks.borrow());
        self.busy |= self.app.tells_that_nothing_is_to_come();
        let started = Clock::now();
        for part in &mut parts {
            match self.patches_of(part, &lists) {
                Some(own) => patches.extend(own),
                None => lost = true,
            }
        }
        self.spent.diff += started.elapsed();
        if lost {
            patches.clear();
            self.last_root = None;
            slots::clear_pictures(&inner.slots);
            inner.lists.frame_lost();
            self.app.notify();
            self.busy = true;
        }
        let unchanged = lost || (!is_first && patches.is_empty());
        let mut root = match (is_first, parts.is_empty() | unchanged) {
            (true, _) if self.waits => Some(wire::Node::empty()),
            (true, _) => self.last_root.take(),
            (false, true) => None,
            (false, false) => self.keep(&mut patches),
        };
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
            let mut scopes = self.app.inner.scopes.borrow_mut();
            styles.retain(|visit| {
                let contents = tooltips
                    .iter_mut()
                    .filter_map(|response| response.content.as_deref_mut());
                for tree in std::iter::once(root).chain(contents) {
                    tree.for_each_mut(&mut |node| node.styles_mut(visit));
                }
                scopes.styles_mut(visit);
            });
        }
        styles.unsent()
    }

    /// Puts what is due into the tree: the view whole, or each outermost scope that moved, where it
    /// stood. None where the last tree has no such place, and the next frame draws it whole.
    fn draw(&mut self) -> Option<Vec<Part>> {
        let inner = self.app.inner.clone();
        if self.last_root.is_none() {
            inner.scopes.borrow_mut().everything_moved();
        }
        let due = inner.scopes.borrow_mut().falls_due(&inner);
        if due == Due::Scopes(Vec::new()) {
            inner.settles_what_it_drew();
            return Some(Vec::new());
        }
        inner.renders.set(inner.renders.get() + 1);
        inner.scopes.borrow_mut().begins(&due);
        match due {
            Due::Whole => {
                let Lowered {
                    place, node, hits, ..
                } = self.lower_view();
                let was = self.last_root.replace(node);
                let whole = was.map(|was| Part {
                    at: Vec::new(),
                    place,
                    was,
                    hits,
                });
                Some(whole.into_iter().collect())
            }
            Due::Scopes(due) => {
                let lowered = self.lower_scopes(&due);
                self.put_in_place(lowered)
            }
        }
    }

    fn put_in_place(&mut self, lowered: Vec<Lowered>) -> Option<Vec<Part>> {
        let root = self.last_root.as_mut()?;
        let mut stood = {
            let paths: HashMap<&[wire::ElementIdWire], usize> = (lowered.iter().enumerate())
                .map(|(index, lowered)| (lowered.path.as_slice(), index))
                .collect();
            let found = crate::memo::find(root, None, &paths);
            let mut stood = vec![None; lowered.len()];
            for (at, index) in found {
                stood[index] = Some(at);
            }
            stood
        };
        let parts = (lowered.into_iter().zip(stood.iter_mut())).map(|(lowered, at)| {
            let Lowered {
                place,
                path,
                node,
                hits,
            } = lowered;
            let stood = at.take().and_then(|at| {
                let node = std::mem::replace(crate::memo::at_mut(root, &at)?, node);
                Some((at, node))
            });
            debug_assert!(
                stood.is_some(),
                "{} at {path:?} moved, but the last tree has no node at its place",
                place.id
            );
            let (at, was) = stood?;
            Some(Part {
                at,
                place,
                was,
                hits,
            })
        });
        parts.collect()
    }

    /// The patches that turn what stood at `part` into what the frame put there.
    fn patches_of(&mut self, part: &mut Part, lists: &[SentRows]) -> Option<Vec<wire::Patch>> {
        let checks = self.app.inner.drawing.checks();
        let root = self.last_root.as_mut()?;
        let new = crate::memo::at_mut(root, &part.at)?;
        let is_another = !part.at.is_empty() && part.was.identity() != new.identity();
        let mut patches = match is_another & part.hits.is_empty() {
            true => vec![wire::Patch::Replace {
                path: Vec::new(),
                node: std::mem::replace(new, wire::Node::empty()),
            }],
            false => {
                let row = part.place.row;
                crate::memo::keeping(&mut part.was, new, row, &part.hits, lists, checks)?
            }
        };
        for patch in &mut patches {
            patch.path_mut().splice(0..0, part.at.iter().copied());
        }
        Some(patches)
    }

    fn tell_widgets(&self, parts: &[Part], lists: &[SentRows], draws: bool) {
        let kept = |part: &&Part| !(part.hits.is_empty() & lists.is_empty());
        let behind: Vec<Tree<'_>> = (parts.iter().filter(kept))
            .map(|part| Tree {
                around: &part.place.path,
                row: part.place.row,
                node: &part.was,
            })
            .collect();
        let root = self.last_root.as_ref();
        crate::window::send_widgets(&self.app.inner.slots, root, &behind, draws);
    }

    fn lower_view(&mut self) -> Lowered {
        let id = self.entity.id;
        let place = Rc::new(Place {
            path: Vec::new(),
            row: None,
            id: MemoId::Entity(id),
        });
        let (entity, older_host) = (self.entity.clone(), &self.older_host);
        let (spent, own_back) = (&mut self.spent, &mut self.own_back);
        let started = Clock::now();
        let lowers = |window: &mut crate::Window, app: &mut App| {
            let mut rendered = std::time::Duration::ZERO;
            let mut lowering = Lowering::alone(window, app, &place, vec![id]);
            let mut root = lowering.scope(place.clone(), None, |window, app| {
                app.inner.reads(id, std::any::type_name::<V>());
                let element = {
                    let mut cx = Context {
                        app,
                        entity: entity.clone(),
                    };
                    let mut view = entity.held.value.borrow_mut();
                    let view = view.as_mut().expect("entity initialized");
                    view.render(window, &mut cx).into_any_element()
                };
                let element = match older_host.draws() {
                    true => older_host.above(element, app.global::<Theme>(), app.inner.touch.get()),
                    false => element,
                };
                rendered = started.elapsed();
                element
            });
            if older_host.draws() {
                back_at_the_root(&mut root);
            }
            *own_back = (root.interactivity()).and_then(|interactivity| interactivity.on_back);
            spent.render += rendered;
            spent.lower += started.elapsed().saturating_sub(rendered);
            spent.lowered += lowering.lowered();
            root
        };
        let node = drawing(&mut self.app, &self.entity, lowers);
        Lowered {
            place,
            path: Vec::new(),
            node,
            hits: std::mem::take(&mut self.app.inner.scopes.borrow_mut().hits),
        }
    }

    fn lower_scopes(&mut self, due: &[ScopeId]) -> Vec<Lowered> {
        let spent = &mut self.spent;
        let started = Clock::now();
        let lowers = |window: &mut crate::Window, app: &mut App| {
            let inner = app.inner.clone();
            let mut lower = |id: &ScopeId| {
                let (place, recipe, entities, path) = inner.scopes.borrow_mut().lowers_alone(*id);
                let mut lowering = Lowering::alone(window, app, &place, entities);
                let build = recipe.clone();
                let node = lowering.scope(place.clone(), Some(recipe), |window, app| {
                    (build.build)(window, app)
                });
                spent.lowered += lowering.lowered();
                let mut hits = std::mem::take(&mut inner.scopes.borrow_mut().hits);
                for hit in &mut hits {
                    hit.path.drain(..place.path.len());
                }
                Lowered {
                    place,
                    path,
                    node,
                    hits,
                }
            };
            due.iter().map(&mut lower).collect()
        };
        let lowered = drawing(&mut self.app, &self.entity, lowers);
        self.spent.lower += started.elapsed();
        lowered
    }

    /// The root does on Back what the child entity drawn deepest does, else what it does itself.
    fn says_back(&mut self) -> bool {
        let back = self.app.inner.scopes.borrow().back().or(self.own_back);
        match &mut self.last_root {
            Some(root) => says_back(root, back),
            None => false,
        }
    }

    /// A debug build lowers again each scope the frame kept, the outermost first and none twice in
    /// one render, and fails where it draws something else than stands: something it read moved,
    /// and nothing said so. What outlasts its deps is drawn from what is gone, and is not lowered.
    fn checks_what_it_kept(&mut self) {
        let inner = self.app.inner.clone();
        let (spent, render) = (self.spent, self.app.renders());
        inner.still.set(self.drew_still);
        inner.scopes.borrow_mut().checks(Some(render));
        let mut next: Vec<ScopeId> = inner.scopes.borrow().root().into_iter().collect();
        while let Some(id) = next.pop() {
            if inner.scopes.borrow().is_in_what_outlasts(id) {
                continue;
            }
            let was_kept = inner.scopes.borrow().get(id).render != render;
            let id = match was_kept {
                true => self.lowers_again(id),
                false => id,
            };
            next.extend(inner.scopes.borrow().get(id).inside.iter().rev());
        }
        inner.scopes.borrow_mut().checks(None);
        inner.still.set(false);
        self.spent = spent;
    }

    fn lowers_again(&mut self, id: ScopeId) -> ScopeId {
        let inner = self.app.inner.clone();
        let is_the_view = inner.scopes.borrow().root() == Some(id);
        let mut lowered = match is_the_view {
            true => vec![self.lower_view()],
            false => self.lower_scopes(&[id]),
        };
        let Lowered {
            place,
            path,
            mut node,
            hits,
        } = lowered.pop().expect("the scope asked for");
        if is_the_view {
            let back = inner.scopes.borrow().back().or(self.own_back);
            says_back(&mut node, back);
        }
        let lists = inner.lists.take_sent();
        let root = self.last_root.as_ref().expect("a tree just drawn");
        let name = match is_the_view {
            true => "what the view itself draws".to_owned(),
            false => format!("memo {} at {path:?}", place.id),
        };
        let mut was = match is_the_view {
            true => root.clone(),
            false => {
                let target = HashMap::from([(path.as_slice(), 0)]);
                let found = crate::memo::find(root, None, &target).into_keys().next();
                let at = found.unwrap_or_else(|| panic!("{name} stands nowhere in its tree"));
                crate::memo::at(root, &at).clone()
            }
        };
        crate::memo::take_what_was_typed(&mut was, &node);
        let kept = was.clone();
        let patches = crate::memo::keeping(&mut was, &mut node, place.row, &hits, &lists, true);
        let why = "its deps leave out something it reads, or what moved said nothing";
        crate::memo::draws_the_same(&kept, &patches.unwrap_or_default(), &name, why);
        let again = inner.scopes.borrow().at(&place);
        again.expect("the scope just lowered")
    }

    /// The tree whole in place of `patches` where they are no fewer than its nodes, and the last
    /// tree till it is sent.
    fn keep(&mut self, patches: &mut Vec<wire::Patch>) -> Option<wire::Node> {
        let mut tree = self.last_root.take()?;
        let only_props = patches
            .iter()
            .all(|patch| matches!(patch, wire::Patch::Props { .. }));
        if only_props || holds_more_than(&tree, &mut patches.len()) {
            self.last_root = Some(tree);
            return None;
        }
        put_back(&mut tree, std::mem::take(patches));
        Some(tree)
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

fn holds_more_than(tree: &wire::Node, nodes: &mut usize) -> bool {
    match nodes.checked_sub(1) {
        Some(left) => {
            *nodes = left;
            (tree.children().iter()).any(|child| holds_more_than(child, nodes))
        }
        None => true,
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

fn says_back(root: &mut wire::Node, back: Option<u32>) -> bool {
    let wire::Node::Container(wire::ContainerNode { interactivity, .. }) = root else {
        return false;
    };
    if interactivity.as_ref().and_then(|own| own.on_back) == back {
        return false;
    }
    interactivity.get_or_insert_default().on_back = back;
    if interactivity.as_deref() == Some(&wire::Interactivity::default()) {
        *interactivity = None;
    }
    true
}

/// Runs `lowers` as the view is drawn: it reads the state and changes nothing of it, and what the
/// frame draws no more is let go of at its end. A debug build looks at the state before and after the
/// whole draw, and not again around each row a list asks the view for.
fn drawing<V: View, R>(
    app: &mut App,
    entity: &Entity<V>,
    lowers: impl FnOnce(&mut crate::Window, &mut App) -> R,
) -> R {
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    let (undrawn, looked_at) = {
        let undrawn = entity.read(|view| encode_snapshot_for_notify_check::<V>(view));
        (undrawn, app.inner.root.take())
    };
    let inner = app.inner.clone();
    inner.drawing.begin();
    let lowered = app.update(|app| {
        let mut window = app.window();
        let lowered = lowers(&mut window, app);
        app.inner.settles_what_it_drew();
        lowered
    });
    inner.drawing.end();
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    {
        inner.root.set(looked_at);
        let drawn = entity.read(|view| encode_snapshot_for_notify_check::<V>(view));
        assert!(
            undrawn == drawn,
            "drawing the view changed its state: a render only reads it"
        );
    }
    #[cfg(not(all(debug_assertions, not(target_arch = "wasm32"))))]
    let _ = entity;
    lowered
}

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
fn encode_snapshot_for_notify_check<V: View>(view: &dyn std::any::Any) -> Vec<u8> {
    let view = view.downcast_ref::<V>().expect("the root view");
    crate::undrawn::passed_over(|| wire::try_encode(view)).unwrap_or_default()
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
