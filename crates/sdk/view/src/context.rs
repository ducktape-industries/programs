//! Contexts and handles for the entity graph: the root view and the child
//! entities built with [`App::new`] (`cx.new`). The snapshot is the root's
//! serde, and a child the root serializes is in it by value, a new entity
//! of the app it is restored into.
use crate::drawing::Drawing;
use crate::{FocusHandle, Host, Task, Window, executor, slots};
use ::design::wanted::Wanted;
use gpui::{EventEmitter, StyleRefinement, Styled as _, Subscription};
use serde::de::Error as _;
use serde::ser::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::any::{Any, TypeId};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::ops::{Deref, DerefMut};
use std::rc::{Rc, Weak};
use std::task::Poll;

mod events;

use events::About;

/// A step to run on the view: an editor route hands one back, and the
/// driver runs it after the event.
pub type Callback<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

pub(crate) type Globals = std::collections::HashMap<TypeId, Rc<dyn Any>>;

/// What a view runs once when the frame it asked for is drawn ([`Window::request_animation_frame`]).
pub(crate) type AnimationFrameCallback =
    Box<dyn FnOnce(&crate::AnimationFrame, &mut Window, &mut App)>;

#[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
pub(crate) type Root = (u64, fn(&dyn Any) -> Vec<u8>);

pub struct App {
    pub(crate) inner: Rc<AppState>,
    globals: Rc<Globals>,
}
pub(crate) struct AppState {
    pub host: Host,
    pub slots: slots::Context,
    /// Every distinct style the view's trees name, by the id a node
    /// carries: the view's half of the frame's style table.
    pub styles: RefCell<crate::wire::Interner>,
    pub tasks: RefCell<Vec<executor::Running>>,
    pub readers_of_moved_answers: RefCell<Vec<std::task::Waker>>,
    pub readers_of_every_answer: RefCell<Vec<std::task::Waker>>,
    pub readers_of_every_read: RefCell<Vec<std::task::Waker>>,
    pub memory: crate::asks::Memory,
    pub generation: Cell<u64>,
    pub renders: Cell<u64>,
    pub kept_from: Cell<Option<u64>>,
    pub still: Cell<bool>,
    pub draws_unseen: Cell<bool>,
    pub next_focus_id: Cell<u64>,
    pub next_entity_id: Cell<u64>,
    pub events: events::Events,
    pub dirty: Cell<bool>,
    /// The chain's time, as the view last heard it.
    pub time: Cell<Option<u64>>,
    pub landing: Cell<Option<crate::snapshot::Landing>>,
    pub alive: Cell<bool>,
    pub globals: RefCell<Rc<Globals>>,
    pub uniform_lists: crate::element::UniformLists,
    pub lists: crate::list::Lists,
    // What the last tree was drawn by, and what of it moved since.
    pub scopes: RefCell<crate::scopes::Scopes>,
    // Whether the view is being drawn, and whether a debug build's checks run: a draw that does
    // more than read fails, and a kept memo is lowered again and held to what it kept.
    pub drawing: Rc<Drawing>,
    pub said: RefCell<crate::said::Said>,
    pub measured: crate::measured::Measured,
    pub once_read: crate::once_read::Lines,
    #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
    pub root: Cell<Option<Root>>,
    /// The size the view is laid out in, as the host last said
    /// (`Event::Viewport`): what [`Window::viewport_size`] reads.
    pub viewport: Cell<gpui::Size<gpui::Pixels>>,
    pub rem: Cell<gpui::Pixels>,
    pub least_width: Cell<gpui::Rems>,
    /// The device's primary pointer is a finger, as the host last said
    /// (`Event::Pointer`): what [`Window::touch`] reads.
    pub touch: Cell<bool>,
    pub in_card: Cell<bool>,
    pub command_keys: Cell<Option<bool>>,
    pub mac_signs: Cell<bool>,
    pub shortcuts: RefCell<Vec<crate::wire::shortcuts::Keyed>>,
    pub declares: Cell<Option<&'static [crate::Shortcut]>>,
    pub typing: Cell<bool>,
    pub locale: RefCell<Vec<String>>,
    pub pack: Cell<Option<&'static crate::sentence::Pack>>,
    pub asks_its_network: Cell<bool>,
    pub speech: RefCell<crate::sentence::Speech>,
    pub reader: RefCell<Option<Entity<crate::speech::Reader>>>,
    /// The words the state this instance goes on from was said in, until its reader is known.
    pub said_in: RefCell<Option<crate::speech::Answer>>,
    pub animation_frames: RefCell<Vec<(u64, AnimationFrameCallback)>>,
    pub next_animation_frame: Cell<u64>,
    pub event_at: Cell<Option<std::time::Duration>>,
    pub key_from_inside: Cell<bool>,
    pub by_hand: Cell<bool>,
}
impl AppState {
    pub fn style(&self, style: &StyleRefinement) -> crate::wire::StyleId {
        let text = &style.text;
        let is_clamped_and_names_no_end = text.line_clamp.is_some() & text.text_overflow.is_none();
        let mut styles = self.styles.borrow_mut();
        match is_clamped_and_names_no_end {
            true => styles.intern(&style.clone().text_ellipsis()),
            false => styles.intern(style),
        }
    }
    /// Something every subtree may read changed: each one kept lowers again.
    pub fn forget_kept(&self) {
        self.scopes.borrow_mut().everything_moved();
        self.lists.all_are_due();
    }
    pub fn reads(&self, entity: u64, of: &'static str) {
        if self.drawing.is_on() {
            self.measured.reads(entity, of);
        }
    }
    fn told<T: PartialEq + Clone + 'static>(
        &self,
        entity: u64,
        of: &'static str,
        answer: &T,
        now: impl Fn() -> Option<T> + 'static,
    ) {
        if self.drawing.is_on() {
            let kept = Some(answer.clone());
            self.measured.told(entity, of, move || now() == kept);
        }
    }

    /// What the frame no longer draws is let go of: its routes, and the lists the host drops.
    pub fn settles_what_it_drew(&self) {
        let gone = self.scopes.borrow_mut().settles();
        for (id, scope) in &gone {
            slots::let_go(&self.slots, &scope.journal);
            self.lists.let_go(&scope.held.lists, *id, &self.slots);
            for path in &scope.held.uniform_lists {
                self.uniform_lists.let_go(path, *id);
            }
        }
        let scopes = self.scopes.borrow();
        self.lists.are_each_drawn_once(|id| scopes.is_live(id));
    }

    pub fn least_room(&self) -> gpui::Pixels {
        let phone = crate::design::NARROW.0;
        let least = match self.touch.get() {
            true => phone,
            false => phone.min(self.least_width.get().0),
        };
        gpui::Rems(least).to_pixels(self.rem.get())
    }

    pub fn is_narrow(&self) -> bool {
        self.viewport.get().width < self.least_room()
    }
}
impl App {
    pub(crate) fn styles(&self) -> crate::wire::Styles {
        let mut styles = crate::wire::Styles::default();
        styles
            .extend(self.inner.styles.borrow_mut().unsent())
            .expect("the host takes the styles");
        styles
    }

    pub(crate) fn for_driver() -> Self {
        let host = Host::default();
        let slots = slots::Context::with_host(host.clone());
        let drawing = host.drawing();
        let mut globals = std::collections::HashMap::new();
        globals.insert(
            TypeId::of::<crate::Theme>(),
            Rc::new(crate::Theme::default()) as Rc<dyn Any>,
        );
        let globals = Rc::new(globals);
        Self {
            globals: globals.clone(),
            inner: Rc::new(AppState {
                host,
                slots,
                styles: RefCell::default(),
                tasks: RefCell::default(),
                readers_of_moved_answers: RefCell::default(),
                readers_of_every_answer: RefCell::default(),
                readers_of_every_read: RefCell::default(),
                memory: Default::default(),
                generation: Cell::new(0),
                renders: Cell::new(0),
                kept_from: Cell::new(None),
                still: Cell::new(false),
                draws_unseen: Cell::new(false),
                next_focus_id: Cell::new(0),
                next_entity_id: Cell::new(0),
                events: Default::default(),
                dirty: Cell::new(true),
                time: Cell::new(None),
                landing: Cell::default(),
                alive: Cell::new(true),
                globals: RefCell::new(globals),
                uniform_lists: Default::default(),
                lists: Default::default(),
                scopes: RefCell::default(),
                drawing,
                said: RefCell::default(),
                measured: Default::default(),
                once_read: Default::default(),
                #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
                root: Cell::new(None),
                viewport: Cell::default(),
                rem: Cell::new(gpui::px(crate::design::ROOT as f32)),
                least_width: Cell::new(crate::design::NARROW),
                touch: Cell::default(),
                in_card: Cell::default(),
                command_keys: Cell::default(),
                mac_signs: Cell::default(),
                shortcuts: RefCell::default(),
                declares: Cell::default(),
                typing: Cell::default(),
                locale: RefCell::default(),
                pack: Cell::default(),
                asks_its_network: Cell::default(),
                speech: RefCell::default(),
                reader: RefCell::default(),
                said_in: RefCell::default(),
                animation_frames: RefCell::default(),
                next_animation_frame: Cell::new(0),
                event_at: Cell::new(None),
                key_from_inside: Cell::new(false),
                by_hand: Cell::new(false),
            }),
        }
    }
    pub fn host(&self) -> Host {
        self.inner.host.clone()
    }
    pub fn haptic(&self, haptic: crate::methods::Haptic) {
        self.host().haptic(haptic);
    }
    /// The device's primary pointer is a finger, as [`Window::touch`] says it.
    pub fn touch(&self) -> bool {
        self.inner.touch.get()
    }
    /// Whether the app already draws a frame with Close around this view. Render its body alone.
    pub fn in_card(&self) -> bool {
        self.inner.in_card.get()
    }
    /// How large the reader's text is, as [`Window::rem_size`] says it.
    pub fn rem_size(&self) -> gpui::Pixels {
        self.inner.rem.get()
    }
    // What the view keeps on this device (`store`): `cx.store().get(key)`.
    pub fn store(&self) -> crate::store::Store {
        crate::store::Store(self.host())
    }
    pub fn measure<T: PartialEq + Clone + 'static>(
        &self,
        of: impl Fn(gpui::Size<gpui::Pixels>) -> T + 'static,
    ) -> T {
        self.inner.measured.answer(self.inner.viewport.get(), of)
    }
    /// The chain's time is `now`, as the view hears it of `ChainHeads`: what a draw told of it
    /// ([`timed`](Self::timed)) is drawn again where it reads otherwise now, and nothing else.
    pub fn time_is(&self, now: u64) {
        self.inner.time.set(Some(now));
        if self.inner.scopes.borrow_mut().time_moved(now) {
            self.inner.dirty.set(true);
        }
    }
    /// What `of` makes of the chain's time, None till the view was told one: an age's words, a
    /// clock's. A draw asks it as it does [`measure`](Self::measure), and the part that asked is drawn
    /// again once the answer is another.
    pub fn timed<T: PartialEq + Clone + 'static>(
        &self,
        of: impl Fn(u64) -> T + 'static,
    ) -> Option<T> {
        self.by_time(move |time| time.map(&of))
    }
    /// Like [`timed`](Self::timed), with the same question asked before the first head. Where the
    /// answer then is still true at that head, there is nothing to draw again.
    pub fn by_time<T: PartialEq + Clone + 'static>(
        &self,
        of: impl Fn(Option<u64>) -> T + 'static,
    ) -> T {
        self.inner.measured.at_time(self.inner.time.get(), of)
    }
    #[track_caller]
    pub fn spawn<R: 'static>(&self, f: impl AsyncFnOnce(&mut AsyncApp) -> R + 'static) -> Task<R> {
        self.inner.drawing.refuses("a task started");
        let inner = Rc::downgrade(&self.inner);
        let begins = |run| async move { f(&mut AsyncApp { inner, run }).await };
        let (task, running) = executor::task(begins, self.inner.host.press());
        self.inner.tasks.borrow_mut().push(running);
        task
    }
    pub(crate) fn window(&self) -> Window {
        Window::new(self.inner.clone())
    }
    pub(crate) fn by_hand(&self) -> bool {
        self.inner.by_hand.get()
    }
    pub(crate) fn settle(&mut self) -> bool {
        loop {
            let mut tasks = std::mem::take(&mut *self.inner.tasks.borrow_mut());
            self.update(|app| executor::poll(&mut tasks, &app.inner.host));
            self.refresh_globals();
            let spawned = !self.inner.tasks.borrow().is_empty();
            tasks.append(&mut self.inner.tasks.borrow_mut());
            let (due, still_woken) = (executor::due(&tasks), executor::ready(&tasks));
            *self.inner.tasks.borrow_mut() = tasks;
            if !spawned && !due {
                return still_woken;
            }
        }
    }
    pub(crate) fn settle_once_every_answer_is_heard(&mut self) -> bool {
        loop {
            let still_woken = self.settle();
            let mut readers =
                std::mem::take(&mut *self.inner.readers_of_moved_answers.borrow_mut());
            if readers.is_empty() && !still_woken {
                readers = self.readers_with_nothing_to_come();
            }
            if readers.is_empty() {
                return still_woken;
            }
            for reader in readers {
                reader.wake();
            }
        }
    }
    fn readers_with_nothing_to_come(&self) -> Vec<std::task::Waker> {
        let waited_for = self.waited_for().into_iter();
        let over = waited_for.filter(|(_, is_over)| *is_over);
        over.flat_map(|(readers, _)| readers.take()).collect()
    }
    pub(crate) fn tells_that_nothing_is_to_come(&self) -> bool {
        let mut waited_for = self.waited_for().into_iter();
        waited_for.any(|(readers, is_over)| is_over && !readers.borrow().is_empty())
    }
    /// Who waits until nothing is to come, and whether that is so. A view still to be drawn may ask as
    /// it is.
    fn waited_for(&self) -> [(&RefCell<Vec<std::task::Waker>>, bool); 2] {
        let app = &self.inner;
        let is_drawn = !app.dirty.get();
        let has_every_answer = !app.host.waits_for_an_answer();
        let has_every_read = !app.memory.is_being_read();
        [
            (&app.readers_of_every_answer, is_drawn & has_every_answer),
            (&app.readers_of_every_read, is_drawn & has_every_read),
        ]
    }
    fn all_heard(&self) -> impl Future<Output = ()> + 'static + use<> {
        self.woken_among(|app| &app.readers_of_moved_answers)
    }
    fn woken_among(
        &self,
        readers: fn(&AppState) -> &RefCell<Vec<std::task::Waker>>,
    ) -> impl Future<Output = ()> + 'static + use<> {
        let app = Rc::downgrade(&self.inner);
        let mut is_told = false;
        std::future::poll_fn(move |cx| {
            if std::mem::replace(&mut is_told, true) {
                return Poll::Ready(());
            }
            if let Some(app) = app.upgrade() {
                let reader = cx.waker().clone();
                readers(&app).borrow_mut().push(reader);
            }
            Poll::Pending
        })
    }
    pub(crate) fn notify(&self) {
        self.inner.dirty.set(true);
        self.inner
            .generation
            .set(self.inner.generation.get().wrapping_add(1));
    }
    /// The view's own drawing is due, whatever moved.
    pub(crate) fn draws_whole(&self) {
        self.inner.scopes.borrow_mut().root_moved();
        self.notify();
    }
    #[track_caller]
    pub(crate) fn notified(&self, entity: u64) {
        if self.inner.drawing.refuses("cx.notify()") {
            return;
        }
        self.inner.scopes.borrow_mut().entity_moved(entity);
        self.draws_another_size(entity);
    }
    /// Who observes the entity hears it as it does a notify: something it draws moved, if by its
    /// size alone.
    pub(crate) fn draws_another_size(&self, entity: u64) {
        self.notify();
        let press = self.inner.host.press();
        self.inner.events.raise(About::Notified(entity), press);
    }
    pub(crate) fn pane_is_drawn(&mut self, is_drawn: bool) {
        if is_drawn {
            self.inner.host.ask_refused_anew();
        }
        self.update(|app| app.inner.events.emit(About::Drawn, is_drawn, None));
    }
    pub(crate) fn renders(&self) -> u64 {
        self.inner.renders.get()
    }
    pub(crate) fn render_now(&self) -> Render {
        Render {
            at: self.renders(),
            kept_from: self.inner.kept_from.get(),
            still: self.inner.still.get(),
        }
    }
    pub(crate) fn from_state(inner: Rc<AppState>) -> Self {
        let globals = inner.globals.borrow().clone();
        Self { inner, globals }
    }
    pub(crate) fn refresh_globals(&mut self) {
        self.globals = self.inner.globals.borrow().clone();
    }
    #[track_caller]
    pub fn set_global<G: gpui::Global>(&mut self, global: G) {
        self.inner.drawing.refuses("a global set");
        self.set_shared_global(TypeId::of::<G>(), Rc::new(global));
    }
    pub(crate) fn set_shared_global(&mut self, kind: TypeId, global: Rc<dyn Any>) {
        self.inner.forget_kept();
        self.refresh_globals();
        Rc::make_mut(&mut self.globals).insert(kind, global);
        *self.inner.globals.borrow_mut() = self.globals.clone();
        let press = self.inner.host.press();
        self.update(|app| app.inner.events.raise(About::Global(kind), press));
    }
    pub fn global<G: gpui::Global>(&self) -> &G {
        self.globals
            .get(&TypeId::of::<G>())
            .and_then(|global| global.downcast_ref::<G>())
            .expect("global is not initialized")
    }

    pub fn focus_handle(&mut self) -> FocusHandle {
        let id = self.inner.next_focus_id.get();
        self.inner
            .next_focus_id
            .set(id.checked_add(1).expect("focus handle space exhausted"));
        FocusHandle::new(id)
    }

    /// A child entity: any `'static` state, rendered where its handle is a
    /// child (`.child(entity.clone())`) when it implements [`Render`], and
    /// updated through the handle (`entity.update(cx, |state, cx| ..)`).
    /// Whoever builds a child builds it in [`View::attach`](crate::View::attach),
    /// which runs on a first mount and on a restore alike: a child whose
    /// state the snapshot carries is there already on a restore, and what it
    /// follows and reads is started either way.
    ///
    /// ```
    /// # use serde::{Deserialize, Serialize};
    /// use view::{View, prelude::*, testing::TestAppContext};
    ///
    /// struct Counter {
    ///     count: usize,
    /// }
    /// impl Render for Counter {
    ///     fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
    ///         div().id("count").child(self.count.to_string())
    ///     }
    /// }
    ///
    /// #[derive(Default, Serialize, Deserialize)]
    /// struct Page {
    ///     #[serde(skip)]
    ///     counter: Option<Entity<Counter>>,
    /// }
    /// impl View for Page {
    ///     const NAME: &'static str = "Page";
    ///     fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
    ///         self.counter = Some(cx.new(|_| Counter { count: 0 }));
    ///     }
    /// }
    /// impl Render for Page {
    ///     fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
    ///         let counter = self.counter.clone().expect("attach built it");
    ///         let bump = div().id("bump").role(Role::Button).focusable().child("Bump");
    ///         div().child(counter.clone()).child(bump.on_click(move |_, _, cx| {
    ///             counter.update(cx, |counter, cx| {
    ///                 counter.count += 1;
    ///                 cx.notify();
    ///             })
    ///         }))
    ///     }
    /// }
    ///
    /// let mut cx = TestAppContext::new();
    /// cx.open::<Page>();
    /// cx.simulate_click("Bump");
    /// assert!(cx.has_text("1"));
    /// ```
    ///
    /// [`Render`]: crate::Render
    #[expect(clippy::new_ret_no_self, reason = "matches GPUI's App::new entity API")]
    pub fn new<T: 'static>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T> {
        let entity = Entity::reserve(self);
        self.update(|app| {
            let value = build(&mut Context {
                app,
                entity: entity.clone(),
            });
            *entity.held.value.borrow_mut() = Some(value);
        });
        entity
    }
    pub(crate) fn keeps_while_drawn<T: 'static>(
        &mut self,
        is_still: impl FnOnce(&T) -> bool,
        make: impl FnOnce(&mut App) -> T,
    ) -> Rc<T> {
        let slots = self.inner.slots.clone();
        slots::kept_while_drawn(&slots, is_still, || make(self))
    }
}

/// What an entity is reached through, as in gpui: the [`App`] a listener
/// gets, an entity's [`Context`], or a task's [`AsyncApp`].
pub trait AppContext {
    /// Runs `f` on the app; [`Released`] once the view is gone, which only
    /// a task's context outlives.
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> Result<R, Released>;
}
/// The render something is drawn in, as what asks whether it stood on screen counts it: a subtree
/// kept since an earlier render was on screen in every one between.
#[derive(Clone, Copy)]
pub(crate) struct Render {
    pub(crate) at: u64,
    kept_from: Option<u64>,
    pub(crate) still: bool,
}
impl Render {
    pub(crate) fn follows(self, last: u64) -> bool {
        !self.still && self.stood(last)
    }
    fn stood(self, last: u64) -> bool {
        self.at - last <= 1 || self.kept_from.is_some_and(|from| last >= from)
    }
}
#[cfg(test)]
impl From<u64> for Render {
    fn from(at: u64) -> Self {
        Self {
            at,
            kept_from: None,
            still: false,
        }
    }
}

impl AppContext for App {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> Result<R, Released> {
        Ok(f(self))
    }
}
impl<T> AppContext for Context<'_, T> {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> Result<R, Released> {
        Ok(f(self.app))
    }
}
impl AppContext for AsyncApp {
    fn with_app<R>(&mut self, f: impl FnOnce(&mut App) -> R) -> Result<R, Released> {
        let state = self.inner.upgrade().ok_or(Released)?;
        Ok(f(&mut App::from_state(state)))
    }
}

#[derive(Clone)]
pub struct AsyncApp {
    inner: Weak<AppState>,
    run: executor::Run,
}
impl AsyncApp {
    pub(crate) fn run(&self) -> executor::Run {
        self.run.clone()
    }
    pub fn host(&self) -> Host {
        self.inner.upgrade().expect("app released").host.clone()
    }
    pub fn store(&self) -> crate::store::Store {
        crate::store::Store(self.host())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Released;
impl std::fmt::Display for Released {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("entity released")
    }
}
impl std::error::Error for Released {}

pub(crate) struct Held<T> {
    pub(crate) value: RefCell<Option<T>>,
    id: u64,
    app: Weak<AppState>,
}
impl<T> Drop for Held<T> {
    fn drop(&mut self) {
        if let Some(app) = self.app.upgrade() {
            app.events.release(self.id);
        }
    }
}

/// A handle to an entity: the root view, or a child built with
/// [`App::new`]. Clones share the state; it lives while a handle does, and
/// what observes or subscribes to it hears nothing once the last is dropped.
/// It serializes as its state does, and reads back as a new entity.
pub struct Entity<T> {
    pub(crate) held: Rc<Held<T>>,
    pub(crate) id: u64,
}
pub struct WeakEntity<T> {
    held: Weak<Held<T>>,
}
impl<T> PartialEq for Entity<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl<T> Clone for Entity<T> {
    fn clone(&self) -> Self {
        Self {
            held: self.held.clone(),
            id: self.id,
        }
    }
}
impl<T> Clone for WeakEntity<T> {
    fn clone(&self) -> Self {
        Self {
            held: self.held.clone(),
        }
    }
}

thread_local! {
    static RESTORED_INTO: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub(crate) fn restored_into<R>(app: &App, read: impl FnOnce() -> R) -> R {
    let app = App::from_state(app.inner.clone());
    let outer = RESTORED_INTO.replace(Some(app));
    let restored = read();
    RESTORED_INTO.set(outer);
    restored
}

impl<T: Serialize> Serialize for Entity<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.held.value.try_borrow().as_deref() {
            Ok(Some(state)) => state.serialize(serializer),
            Ok(None) => Err(S::Error::custom("the entity is being built")),
            Err(_) => Err(S::Error::custom("the entity is being updated")),
        }
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Entity<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let state = T::deserialize(deserializer)?;
        RESTORED_INTO.with_borrow(|app| match app {
            Some(app) => {
                let entity = Entity::reserve(app);
                *entity.held.value.borrow_mut() = Some(state);
                Ok(entity)
            }
            None => Err(D::Error::custom(
                "an entity is read back only into a view being restored",
            )),
        })
    }
}
impl<T> Entity<T> {
    pub(crate) fn reserve(app: &App) -> Self {
        let id = app.inner.next_entity_id.get();
        app.inner.next_entity_id.set(id + 1);
        Self {
            held: Rc::new(Held {
                value: RefCell::new(None),
                id,
                app: Rc::downgrade(&app.inner),
            }),
            id,
        }
    }
    pub fn downgrade(&self) -> WeakEntity<T> {
        WeakEntity {
            held: Rc::downgrade(&self.held),
        }
    }
    /// The entity's state. Read while a view is drawn, it is part of what is
    /// drawn: a child entity kept from the last frame is drawn again once an
    /// entity its render read notifies.
    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.get())
    }
    /// The entity's state, borrowed for a line or two: what updates this
    /// entity while it is held panics, as an update inside its own does.
    pub fn get(&self) -> Ref<'_, T> {
        if let Some(app) = self.held.app.upgrade() {
            app.reads(self.id, std::any::type_name::<T>());
        }
        Ref::map(self.held.value.borrow(), |state| {
            state.as_ref().expect("entity initialized")
        })
    }
}
/// An entity's state being changed in place ([`Entity::as_mut`]). Letting it
/// go notifies the entity when something was written through it.
pub struct EntityMut<'a, T> {
    state: RefMut<'a, T>,
    app: Weak<AppState>,
    id: u64,
    was_written: bool,
}
impl<T> Deref for EntityMut<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.state
    }
}
impl<T> DerefMut for EntityMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.was_written = true;
        &mut self.state
    }
}
impl<T> Drop for EntityMut<'_, T> {
    fn drop(&mut self) {
        let app = self.app.upgrade().filter(|_| self.was_written);
        if let Some(app) = app {
            App::from_state(app).notified(self.id);
        }
    }
}
impl<T: 'static> Entity<T> {
    /// What `of` makes of the entity's state: the marks of one row, whether there are any. A draw asks
    /// it as it does [`App::measure`], and the part that asked is drawn again once the answer is
    /// another, however often the entity notifies for something else.
    pub fn tells<R: PartialEq + Clone + 'static>(&self, of: impl Fn(&T) -> R + 'static) -> R {
        let of = move |held: &Held<T>| held.value.borrow().as_ref().map(&of);
        let answer = of(&self.held).expect("entity initialized");
        if let Some(app) = self.held.app.upgrade() {
            let held = Rc::downgrade(&self.held);
            let now = move || of(&*held.upgrade()?);
            app.told(self.id, std::any::type_name::<T>(), &answer, now);
        }
        answer
    }
    /// What `of` makes of this entity and `other` together, asked as [`Entity::tells`] asks one: the
    /// part that asked is drawn again once either moved and the answer is another.
    pub fn tells_with<U: 'static, R: PartialEq + Clone + 'static>(
        &self,
        other: &Entity<U>,
        of: impl Fn(&T, &U) -> R + 'static,
    ) -> R {
        let of = move |held: &Held<T>, other: &Held<U>| {
            let (held, other) = (held.value.borrow(), other.value.borrow());
            Some(of(held.as_ref()?, other.as_ref()?))
        };
        let answer = of(&self.held, &other.held).expect("entities initialized");
        if let Some(app) = self.held.app.upgrade() {
            let held = (Rc::downgrade(&self.held), Rc::downgrade(&other.held));
            let now = Rc::new(move || of(&*held.0.upgrade()?, &*held.1.upgrade()?));
            let as_other = now.clone();
            app.told(self.id, std::any::type_name::<T>(), &answer, move || now());
            app.told(other.id, std::any::type_name::<U>(), &answer, move || {
                as_other()
            });
        }
        answer
    }
    /// The entity's state, to change where it is held, as gpui's `as_mut`
    /// hands it: it notifies once it is let go, if anything was written.
    pub fn as_mut(&self) -> EntityMut<'_, T> {
        EntityMut {
            state: RefMut::map(self.held.value.borrow_mut(), |state| {
                state.as_mut().expect("entity initialized")
            }),
            app: self.held.app.clone(),
            id: self.id,
            was_written: false,
        }
    }
    /// Runs `f` on the entity's state: from a listener (`cx` is its `App`
    /// or an entity's `Context`) or a task (its `AsyncApp`). What `f`
    /// changes renders once it calls `cx.notify()`. In a draw it reads the entity,
    /// as [`read`](Self::read) does.
    pub fn update<C: AppContext, R>(
        &self,
        cx: &mut C,
        f: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> R {
        cx.with_app(|app| {
            let mut window = app.window();
            app.inner.reads(self.id, std::any::type_name::<T>());
            self.update_in_window(app, &mut window, |state, _, cx| f(state, cx))
        })
        .expect("the view this entity belongs to is gone")
    }
    pub(crate) fn update_in_window<R>(
        &self,
        app: &mut App,
        window: &mut Window,
        f: impl FnOnce(&mut T, &mut Window, &mut Context<T>) -> R,
    ) -> R {
        assert!(
            self.held.app.ptr_eq(&Rc::downgrade(&app.inner)),
            "entity belongs to another app"
        );
        app.update(|app| {
            app.refresh_globals();
            let mut value = self.held.value.borrow_mut();
            let state = value.as_mut().expect("entity initialized");
            #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
            let check = app
                .inner
                .root
                .get()
                .filter(|(root, _)| *root == self.id)
                .map(|(_, encode)| {
                    let measured = &app.inner.measured;
                    let before = measured.aside(|| encode(&*state));
                    (encode, before, app.inner.generation.get())
                });
            let mut cx = Context {
                app,
                entity: self.clone(),
            };
            let result = f(state, window, &mut cx);
            #[cfg(all(debug_assertions, not(target_arch = "wasm32")))]
            if let Some((encode, before, notified)) = check {
                let inner = &cx.app.inner;
                assert!(
                    notified != inner.generation.get()
                        || before == inner.measured.aside(|| encode(&*state)),
                    "state changed without cx.notify()"
                );
            }
            result
        })
    }
}
impl<T: 'static> WeakEntity<T> {
    pub fn upgrade(&self) -> Option<Entity<T>> {
        let held = self.held.upgrade()?;
        let is_alive = held.app.upgrade()?.alive.get();
        is_alive.then(|| Entity { id: held.id, held })
    }
    /// [`Entity::update`], or [`Released`] once the entity is gone.
    pub fn update<C: AppContext, R>(
        &self,
        cx: &mut C,
        f: impl FnOnce(&mut T, &mut Context<T>) -> R,
    ) -> Result<R, Released> {
        self.update_in(cx, |state, _, cx| f(state, cx))
    }
    pub fn update_in<C: AppContext, R>(
        &self,
        cx: &mut C,
        f: impl FnOnce(&mut T, &mut Window, &mut Context<T>) -> R,
    ) -> Result<R, Released> {
        let entity = self.upgrade().ok_or(Released)?;
        cx.with_app(|app| {
            let mut window = app.window();
            app.inner.reads(entity.id, std::any::type_name::<T>());
            entity.update_in_window(app, &mut window, f)
        })
    }
}
pub struct Context<'a, V> {
    pub(crate) app: &'a mut App,
    pub(crate) entity: Entity<V>,
}
impl<V> Deref for Context<'_, V> {
    type Target = App;
    fn deref(&self) -> &App {
        self.app
    }
}
impl<V> DerefMut for Context<'_, V> {
    fn deref_mut(&mut self) -> &mut App {
        self.app
    }
}
impl<V> Context<'_, V> {
    pub fn entity(&self) -> Entity<V> {
        self.entity.clone()
    }
    pub fn weak_entity(&self) -> WeakEntity<V> {
        self.entity.downgrade()
    }
}
impl<V: 'static> Context<'_, V> {
    // [`memo`](crate::memo), built by a method of this entity: `build`
    // runs on it, as a listener does, each time the memo is lowered anew.
    pub fn memo<D: PartialEq + 'static, E: crate::IntoElement>(
        &self,
        id: impl Into<gpui::ElementId>,
        deps: D,
        build: impl Fn(&mut V, &mut Window, &mut Context<V>) -> E + 'static,
    ) -> crate::Memo {
        let entity = self.weak_entity();
        let mut memo = crate::memo(id, deps, move |window, app| {
            let entity = entity.upgrade().expect("an entity drawn while it is held");
            entity.update_in_window(app, window, |view, window, cx| {
                crate::IntoElement::into_any_element(build(view, window, cx))
            })
        });
        let held: Rc<dyn Any> = self.entity.held.clone();
        memo.recipe.draws = Some(Rc::downgrade(&held));
        memo
    }
    /// A part of what this entity draws, built by one of its methods and
    /// kept until this entity, or one that `build` read, notifies. It is drawn
    /// again alone where what moved is read in it and nowhere around it: a
    /// composer read from its draft's entity is drawn again at a key press, and
    /// neither the timeline beside it nor the room around them is. `id` is
    /// unique under the nearest element around it with an id, and the element it builds has an id.
    pub fn part<E: crate::IntoElement>(
        &self,
        id: impl Into<gpui::ElementId>,
        build: impl Fn(&mut V, &mut Window, &mut Context<V>) -> E + 'static,
    ) -> crate::Memo {
        self.memo(id, (), move |view, window, cx| {
            let (inner, id) = (&cx.app.inner, cx.entity.id);
            inner.reads(id, std::any::type_name::<V>());
            build(view, window, cx)
        })
    }
    /// The view renders on the next tick: this entity, the parts it draws and
    /// whatever else read it, and nothing around or beside them. What
    /// [`observe`](Self::observe)s this entity hears it once, however often
    /// it notified in one update. A notify while the view is drawn is
    /// dropped, and fails in a debug build: a render only reads.
    #[track_caller]
    pub fn notify(&mut self) {
        self.app.notified(self.entity.id);
    }
    /// Tells what [`subscribe`](Self::subscribe)s to this entity, once the
    /// update that emits is done.
    #[track_caller]
    pub fn emit<E: 'static>(&mut self, event: E)
    where
        V: EventEmitter<E>,
    {
        if self.app.inner.drawing.refuses("cx.emit") {
            return;
        }
        let about = About::Emitted(self.entity.id, TypeId::of::<E>());
        let press = self.app.inner.host.press();
        self.app.inner.events.emit(about, event, press);
    }
    /// Runs `on_event` on this entity for each `E` that `entity` emits,
    /// while the subscription is kept: store it, or `detach` it.
    pub fn subscribe<W: EventEmitter<E>, E: 'static>(
        &mut self,
        entity: &Entity<W>,
        mut on_event: impl FnMut(&mut V, Entity<W>, &E, &mut Context<V>) + 'static,
    ) -> Subscription {
        let (this, emitter) = (self.weak_entity(), entity.downgrade());
        let about = About::Emitted(entity.id, TypeId::of::<E>());
        self.listen(about, move |event, app| {
            let (Some(this), Some(emitter)) = (this.upgrade(), emitter.upgrade()) else {
                return;
            };
            let event = event.downcast_ref::<E>().expect("raised as an E");
            this.update(app, |this, cx| on_event(this, emitter, event, cx));
        })
    }
    /// Runs `on_notify` on this entity once an update in which `entity` called
    /// `cx.notify()` is done, while the subscription is kept.
    pub fn observe<W: 'static>(
        &mut self,
        entity: &Entity<W>,
        mut on_notify: impl FnMut(&mut V, Entity<W>, &mut Context<V>) + 'static,
    ) -> Subscription {
        let (this, observed) = (self.weak_entity(), entity.downgrade());
        self.listen(About::Notified(entity.id), move |_, app| {
            let (Some(this), Some(observed)) = (this.upgrade(), observed.upgrade()) else {
                return;
            };
            this.update(app, |this, cx| on_notify(this, observed, cx));
        })
    }
    /// Runs `on_notify` on this entity once an update in which it called
    /// `cx.notify()` is done: where what follows from the state as a whole is
    /// brought up to it, before the view is drawn. It hears itself as it
    /// begins too, a view once its window is known, and notifies in turn only
    /// when it moved something, or it would hear itself for ever.
    pub fn observe_self(
        &mut self,
        mut on_notify: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Subscription {
        let (this, about) = (self.weak_entity(), About::Notified(self.entity.id));
        let heard = self.listen(about, move |_, app| {
            if let Some(this) = this.upgrade() {
                let mut window = app.window();
                this.update_in_window(app, &mut window, |this, window, cx| {
                    on_notify(this, window, cx)
                });
            }
        });
        let press = self.app.inner.host.press();
        self.app.inner.events.raise(about, press);
        heard
    }
    /// Runs `on_moved` on this entity once the host draws the view's pane no more (`false`: under a
    /// closed menu, behind another tab) and as it draws it again (`true`); a view starts drawn. What is
    /// followed only to be drawn is followed by this, never by
    /// [`HostVisible`](crate::methods::HostVisible), which is `false` too for a pane in plain sight
    /// whose window is behind another. `false` comes ahead of whatever else the view is told next, so a
    /// pane hidden and drawn again with nothing told between hears neither: what a person coming back
    /// must find read anew goes by `HostVisible`.
    pub fn observe_drawn(
        &mut self,
        mut on_moved: impl FnMut(&mut V, bool, &mut Context<V>) + 'static,
    ) -> Subscription {
        let this = self.weak_entity();
        self.listen(About::Drawn, move |is_drawn, app| {
            let is_drawn = *is_drawn.downcast_ref::<bool>().expect("raised as a bool");
            if let Some(this) = this.upgrade() {
                this.update(app, |this, cx| on_moved(this, is_drawn, cx));
            }
        })
    }
    /// Runs `on_set` on this entity each time a `G` is set.
    pub fn observe_global<G: gpui::Global>(
        &mut self,
        mut on_set: impl FnMut(&mut V, &mut Context<V>) + 'static,
    ) -> Subscription {
        let this = self.weak_entity();
        self.listen(About::Global(TypeId::of::<G>()), move |_, app| {
            if let Some(this) = this.upgrade() {
                this.update(app, |this, cx| on_set(this, cx));
            }
        })
    }
    fn listen(&self, about: About, hear: impl FnMut(&dyn Any, &mut App) + 'static) -> Subscription {
        let id = self.app.inner.events.listen(about, hear);
        let app = Rc::downgrade(&self.app.inner);
        Subscription::new(move || {
            if let Some(app) = app.upgrade() {
                app.events.forget(id);
            }
        })
    }
    pub fn listener<E: ?Sized, F: Fn(&mut V, &E, &mut Window, &mut Context<V>) + 'static>(
        &self,
        f: F,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static + use<E, F, V> {
        let entity = self.weak_entity();
        move |event, window, app| {
            if let Some(entity) = entity.upgrade() {
                entity.update_in_window(app, window, |view, window, cx| f(view, event, window, cx));
            }
        }
    }
    pub fn processor<E, R, F: Fn(&mut V, E, &mut Window, &mut Context<V>) -> R + 'static>(
        &self,
        f: F,
    ) -> impl Fn(E, &mut Window, &mut App) -> R + 'static + use<E, F, R, V> {
        let entity = self.entity();
        move |event, window, app| {
            entity.update_in_window(app, window, |view, window, cx| f(view, event, window, cx))
        }
    }
    #[track_caller]
    pub fn spawn<R: 'static>(
        &self,
        f: impl AsyncFnOnce(WeakEntity<V>, &mut AsyncApp) -> R + 'static,
    ) -> Task<R> {
        let entity = self.weak_entity();
        self.app.spawn(async move |cx| f(entity, cx).await)
    }
    /// [`spawn`](Self::spawn) for what hears news for as long as it is kept: no press asked for what
    /// the view does on it, whichever started the hearing.
    #[track_caller]
    pub(crate) fn spawn_hearing(
        &self,
        f: impl AsyncFnOnce(WeakEntity<V>, &mut AsyncApp) + 'static,
    ) -> Task<()> {
        self.host().under(None, || self.spawn(f))
    }
}

impl<V: 'static> Context<'_, V> {
    /// Runs `each` on what was noted in `wanted`, once the draw or the read that noted it has gone
    /// on: a draw reads what the view holds and starts nothing, so what it lacks is asked for from
    /// here. It hears them as long as the `Task` is kept.
    pub fn heed<T: Default + PartialEq + 'static>(
        &mut self,
        wanted: &Wanted<T>,
        mut each: impl FnMut(&mut V, T, &mut Context<V>) + 'static,
    ) -> Task<()> {
        let wanted = wanted.clone();
        self.spawn_hearing(async move |this, cx| {
            loop {
                let wants = wanted.next().await;
                if this.update(cx, |view, cx| each(view, wants, cx)).is_err() {
                    return;
                }
            }
        })
    }

    pub fn once_all_landed(
        &mut self,
        each: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) -> Task<()> {
        self.land_after_events(async {}, |view, (), cx| each(view, cx))
    }

    /// Hands what `work` read to `each`, as [`land`](Self::land) does, once all the tick brought is
    /// in the state: what a person typed as the answer landed is there to be weighed against it.
    pub(crate) fn land_after_events<R: 'static>(
        &mut self,
        work: impl Future<Output = R> + 'static,
        each: impl FnOnce(&mut V, R, &mut Context<V>) + 'static,
    ) -> Task<()> {
        let heard = self.app.all_heard();
        let work = Box::pin(work);
        self.spawn(async move |this, cx| {
            let read = work.await;
            heard.await;
            let _ = this.update(cx, |view, cx| each(view, read, cx));
        })
    }

    /// Reads all that the view keeps read again, every answer from the node itself, and runs `each`
    /// once that is drawn. A press whose op landed is let go of there.
    pub fn once_read_anew(
        &mut self,
        each: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) -> Task<()> {
        self.app.inner.memory.asks_anew();
        let read = self.app.woken_among(|app| &app.readers_of_every_read);
        self.once_told(read, each)
    }

    fn once_told(
        &mut self,
        told: impl Future<Output = ()> + 'static,
        each: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) -> Task<()> {
        self.spawn(async move |this, cx| {
            told.await;
            let _ = this.update(cx, |view, cx| each(view, cx));
        })
    }
}

impl<V: crate::View> Context<'_, V> {
    pub fn once_all_answered(
        &mut self,
        each: impl FnOnce(&mut V, &mut Context<V>) + 'static,
    ) -> Task<()> {
        let answered = self.app.woken_among(|app| &app.readers_of_every_answer);
        self.once_told(answered, each)
    }
}

#[cfg(test)]
mod global_tests {
    use super::*;

    struct Counter(usize);
    impl gpui::Global for Counter {}

    #[test]
    fn globals_need_not_clone_and_app_snapshots_refresh_safely() {
        let mut driver = App::for_driver();
        driver.set_global(Counter(1));
        let mut task = App::from_state(driver.inner.clone());
        let old = driver.global::<Counter>();
        task.set_global(Counter(2));
        assert_eq!(old.0, 1);
        driver.refresh_globals();
        assert_eq!(driver.global::<Counter>().0, 2);
    }

    #[test]
    fn updating_a_global_preserves_other_tasks_updates() {
        struct Other(usize);
        impl gpui::Global for Other {}
        let mut driver = App::for_driver();
        let mut task = App::from_state(driver.inner.clone());
        task.set_global(Other(7));
        driver.set_global(Counter(3));
        assert_eq!(driver.global::<Other>().0, 7);
        assert_eq!(driver.global::<Counter>().0, 3);
    }
}
