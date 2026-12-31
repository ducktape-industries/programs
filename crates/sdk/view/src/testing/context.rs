use super::fake_host::moves_the_tree;
use super::focus::{self, Focus};
use super::{
    FakeHost, assert_frame_accessible, assert_taken_whole, button, chain_to, input, keys,
    take_patches, texts,
};
use std::collections::HashMap;

use crate::{
    App, Context, Driver, Entity, View, Window,
    host::Host,
    methods::{HostNavigate, Navigation},
    wire::{self, DispatchPhase, Event, Frame, Interactivity, Node},
};

trait TestDriver {
    fn tick(&mut self, events: Vec<Event>) -> (Frame, usize, std::time::Duration);
    fn spent(&self) -> crate::driver::Spent;
    fn app_mut(&mut self) -> &mut App;
    fn host(&self) -> Host;
    fn snapshot(&self) -> Result<Vec<u8>, String>;
    fn renders(&self) -> u64;
    fn looks(&self) -> u64;
}
impl<V: View> TestDriver for Driver<V> {
    fn tick(&mut self, events: Vec<Event>) -> (Frame, usize, std::time::Duration) {
        self.tick_with(events, |frame| {
            let started = std::time::Instant::now();
            let bytes = wire::encode(frame).len();
            (frame.clone(), bytes, started.elapsed())
        })
    }
    fn spent(&self) -> crate::driver::Spent {
        self.spent
    }
    fn app_mut(&mut self) -> &mut App {
        self.app_mut()
    }
    fn host(&self) -> Host {
        self.host()
    }
    fn snapshot(&self) -> Result<Vec<u8>, String> {
        self.snapshot()
    }
    fn renders(&self) -> u64 {
        self.app.renders()
    }
    fn looks(&self) -> u64 {
        self.looks
    }
}

/// What one tick cost: what the view did and what crossed to the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TickReport {
    /// The view rendered: it called `cx.notify()`, or the host had no tree.
    pub rendered: bool,
    /// Nodes in the tree the host shows after the tick.
    pub nodes: usize,
    /// Patches the frame carried; none when it sent the tree whole or
    /// nothing changed.
    pub patches: usize,
    /// The frame's encoded size: the bytes the host decodes for the tick.
    pub bytes: usize,
    pub requests: usize,
    pub busy: bool,
    // Nodes the view lowered for the tick: the whole tree when it rendered
    // and kept nothing.
    pub lowered: usize,
    // The time the view spent rendering its root into elements, lowering
    // them, diffing the tree against the last, and encoding the frame: a
    // native test's measure of a tick's cost, on this machine's clock.
    pub render: std::time::Duration,
    pub lower: std::time::Duration,
    pub diff: std::time::Duration,
    pub encode: std::time::Duration,
    pub whole: std::time::Duration,
}

/// One view and its [`FakeHost`], driven as the app drives it: every
/// `simulate_*` sends what the host sends for that input and ticks until the
/// view parks. Each frame is held to the host's rules: its sanitizer, the
/// accessibility audit, the request budget, and keys delivered only along
/// the focus path.
#[derive(Default)]
pub struct TestAppContext {
    host: FakeHost,
    driver: Option<Box<dyn TestDriver>>,
    frame: Frame,
    tree: Option<Node>,
    nodes: usize,
    held_to: Option<HeldTo>,
    styles: wire::Styles,
    eased: super::EasedLengths,
    played: super::Played,
    reports: Vec<TickReport>,
    focus: Option<Focus>,
    pressed_on: Option<Vec<wire::ElementIdWire>>,
    dialog_openers: HashMap<Vec<wire::ElementIdWire>, Option<Focus>>,
    globals: crate::context::Globals,
    ticks: u64,
    fields: HashMap<Vec<wire::ElementIdWire>, HostField>,
    typed_in: Option<TypedIn>,
    text_revision: u64,
    viewport: Option<(f32, f32)>,
    rem: Option<f32>,
    sensors: HashMap<Vec<wire::ElementIdWire>, [f32; 4]>,
    touch: bool,
    by_key: bool,
    focused_within: Vec<Vec<wire::ElementIdWire>>,
    undrawn: bool,
    told_undrawn: bool,
    command_keys: bool,
    host_opened: Vec<String>,
    shortcuts: Vec<wire::shortcuts::Keyed>,
    keys_unsaid: bool,
    languages: Vec<String>,
    input_clock: std::time::Duration,
    pub(super) fits: Option<(f32, crate::design::Ladder)>,
}

/// What the tree is held to beside its own styles. A tick that moves neither these nor the tree shows
/// what was judged already, and most ticks of a test are such.
#[derive(PartialEq)]
struct HeldTo {
    touch: bool,
    faint: gpui::Hsla,
    dense: Vec<Vec<wire::ElementIdWire>>,
    fits: Option<(f32, crate::design::Ladder)>,
}

/// The field that has the keyboard, by the document it shows.
struct TypedIn {
    path: Vec<wire::ElementIdWire>,
    document: u64,
}

impl TypedIn {
    fn assert_stays(&self, root: &Node) {
        let shows_it = |node: &Node| matches!(node, Node::Field { generation, .. } if *generation == self.document);
        let now = super::chain(root, &mut |chain| shows_it(chain.last().unwrap()));
        let Some(now) = now.map(|chain| super::authored_path(&chain)) else {
            return;
        };
        panic!(
            "the field that had the keyboard at {:?} stands at {now:?} now, and the host knows a \
             field by the ids it stands within: whoever was typing lost the keyboard, the caret and \
             the syllable under way. Draw the same ids around it in every frame, and give none to \
             what comes and goes around it (README, \"What is gpui and what is ours\")",
            self.path
        );
    }
}

struct HostField {
    generation: u64,
    text: String,
    tokens: Vec<wire::TextToken>,
    marks: Vec<wire::TextMark>,
    view_marks: Vec<wire::TextMark>,
    view_revision: u64,
    cursor: wire::TextRange,
    edits: Vec<(u64, wire::Edit)>,
    steps: undo::Steps,
}

impl HostField {
    fn edits_after(&self, revision: u64) -> impl Iterator<Item = wire::Edit> + '_ {
        let after = self.edits.iter().filter(move |(at, _)| *at > revision);
        after.map(|(_, edit)| *edit)
    }

    fn puts(&mut self, made: &[wire::TakenEdit]) -> Option<wire::Edit> {
        let edits = undo::one_by_one(made);
        for (edit, made) in edits.iter().zip(made.iter().rev()) {
            self.tokens = tokens_beside(*edit, &self.tokens);
            let token = made.token.clone().map(|id| wire::TextToken {
                range: wire::TextRange {
                    start: edit.range.start,
                    end: edit.range.start + edit.len,
                },
                id,
            });
            self.tokens.extend(token);
        }
        self.tokens.sort_by_key(|token| token.range.start);
        let read = std::mem::take(&mut self.text);
        self.text = wire::put_in(&read, made)
            .unwrap_or_else(|| panic!("an edit off the field's text {read:?}: {made:?}"));
        self.marks = wire::carry_marks(&self.marks, edits.iter().copied());
        let edit = edits.into_iter().reduce(wire::Edit::then);
        edit.filter(|_| self.text != read)
    }

    fn change(
        &mut self,
        revision: &mut u64,
        edit: Option<wire::Edit>,
        cursor: wire::TextRange,
        by: wire::ChangedBy,
    ) -> wire::TextChange {
        *revision += 1;
        self.cursor = cursor;
        self.edits.extend(edit.map(|edit| (*revision, edit)));
        let marks = self.marks.iter().filter(|mark| mark.mark.reported());
        wire::TextChange {
            generation: self.generation,
            revision: *revision,
            edit,
            text: self.text.clone(),
            cursor,
            preedit: None,
            tokens: self.tokens.clone(),
            marks: Some(marks.cloned().collect()),
            by: Some(by),
        }
    }
}

fn tokens_beside(edit: wire::Edit, tokens: &[wire::TextToken]) -> Vec<wire::TextToken> {
    let after_it = |offset: u32| offset - edit.range.end + edit.range.start + edit.len;
    let stands = |token: &wire::TextToken| {
        let range = token.range;
        let is_before = range.end <= edit.range.start;
        let is_after = range.start >= edit.range.end;
        let range = match (is_before, is_after) {
            (true, _) => range,
            (false, true) => wire::TextRange {
                start: after_it(range.start),
                end: after_it(range.end),
            },
            (false, false) => return None,
        };
        Some(wire::TextToken {
            range,
            id: token.id.clone(),
        })
    };
    tokens.iter().filter_map(stands).collect()
}

/// The window a test host opens a view in, until a test resizes it: a
/// desk's 60% × 70% of 1280 × 764 less the pane's chrome, about what the
/// console gives a new window.
pub const VIEWPORT: (f32, f32) = (766., 501.);

impl TestAppContext {
    /// What `drawn_until_parked` calls the view's own drawing, which no memo is.
    pub const THE_VIEW: &'static str = "the view itself";

    pub fn new() -> Self {
        Self::default()
    }
    pub fn host(&self) -> FakeHost {
        self.host.clone()
    }
    pub fn open<V: View>(&mut self) -> Entity<V> {
        self.open_dressed(|_| {})
    }
    pub fn open_dressed<V: View>(&mut self, dress: fn(&mut V)) -> Entity<V> {
        self.declare::<V>();
        let driver = Driver::<V>::dressed_in(self.fresh_app(), None, dress);
        let entity = driver.entity();
        self.mount(Box::new(driver));
        entity
    }
    pub fn snapshot(&self) -> Result<Vec<u8>, String> {
        self.driver.as_ref().expect("open a view first").snapshot()
    }
    /// The pane closes: its view is gone, and what it held of the host with it.
    pub fn close(&mut self) {
        self.driver = None;
        self.host.reset_connection();
    }
    /// A redeploy: the view restored from `bytes` in a fresh instance, as
    /// the app swaps it in. The host keeps its focus where it was.
    pub fn restore<V: View>(&mut self, bytes: &[u8]) -> Result<Entity<V>, String> {
        self.restore_dressed(bytes, |_| {})
    }
    pub fn restore_dressed<V: View>(
        &mut self,
        bytes: &[u8],
        dress: fn(&mut V),
    ) -> Result<Entity<V>, String> {
        self.declare::<V>();
        let driver = Driver::<V>::from_snapshot_dressed(self.fresh_app(), bytes, dress)?;
        let entity = driver.entity();
        self.mount(Box::new(driver));
        Ok(entity)
    }
    fn declare<V: View>(&self) {
        assert!(
            V::ICON.is_empty() || super::bundled(V::ICON),
            "{}: the app bundles no such icon (gpui-kit's AllAssets), so it lists {} by its initial",
            V::ICON,
            V::NAME
        );
        for place in V::PLACES {
            assert!(
                super::bundled(place.icon),
                "{}: the app bundles no such icon (gpui-kit's AllAssets) for the place {}",
                place.icon,
                place.name
            );
        }
        let declares = crate::Manifested::of_view::<V>().declares();
        self.host.declare(declares.collect());
    }
    fn mount(&mut self, driver: Box<dyn TestDriver>) {
        self.host.reset_connection();
        self.driver = Some(driver);
        self.frame = Frame::default();
        self.tree = None;
        self.typed_in = self.typing_in();
        self.fields.clear();
        self.sensors.clear();
        self.dialog_openers.clear();
        self.styles = wire::Styles::default();
        self.held_to = None;
        self.eased = super::EasedLengths::new();
        self.played = super::Played::default();
        self.ticks = 0;
        self.told_undrawn = false;
        let (width, height) = self.viewport.unwrap_or(VIEWPORT);
        let rem = f32::from(self.rem_size());
        let mut facts = vec![
            Event::Viewport { width, height, rem },
            Event::Pointer { touch: self.touch },
            Event::Offset { minutes: 0 },
        ];
        if !self.languages.is_empty() {
            let tags = self.languages.clone();
            facts.push(Event::Locale { tags });
        }
        if !self.keys_unsaid {
            facts.push(self.keys_in_force());
        }
        self.run(facts);
    }
    /// How many times the open view rendered since it was opened or
    /// restored. A view renders on a tick after it called `cx.notify()`,
    /// and only then (or when the host lost its tree): read it before and
    /// after an event to pin what the event costs.
    pub fn renders(&self) -> u64 {
        self.driver.as_ref().expect("open a view first").renders()
    }
    /// How many nodes of the open view's last tree were looked at for the
    /// parts new sizes moved: those on the way to one and beside it, none
    /// for a size every part stands at.
    pub fn looks(&self) -> u64 {
        self.driver.as_ref().expect("open a view first").looks()
    }
    /// How many ticks the open view ran since it was opened or restored:
    /// one per batch of host events, and again while it says it is busy.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }
    // Whether a memo kept from the last frame is lowered again and held to
    // what it kept, failing the test where they differ: on in a debug
    // build. Off, the view keeps what it kept, as a release build does: a
    // test that counts what a tick lowers turns it off.
    pub fn memo_checks(&mut self, on: bool) {
        self.app_mut().inner.drawing.set_checks(on);
    }
    // The memos the last frame the view rendered lowered anew, by id, in
    // the order it reached them: a test pins that an input lowers only
    // the subtrees it changed.
    pub fn memos_lowered(&mut self) -> Vec<String> {
        let scopes = self.app_mut().inner.scopes.borrow();
        scopes.anew.iter().map(|(id, _)| id.to_string()).collect()
    }
    // Runs until nothing is on its way, and says every memo that was lowered anew meanwhile, by id,
    // and `THE_VIEW` where the view itself was: what one piece of news draws, whichever of its
    // answers' ticks drew it. From here on a kept memo is held to nothing, as `memo_checks` off
    // leaves it.
    pub fn drawn_until_parked(&mut self) -> std::collections::BTreeSet<String> {
        self.memo_checks(false);
        let mut drawn = std::collections::BTreeSet::new();
        loop {
            let tick = self.tick(Vec::new());
            if tick.rendered {
                drawn.extend(self.memos_lowered());
                let whole = self.app_mut().inner.scopes.borrow().whole;
                drawn.extend(whole.then(|| Self::THE_VIEW.to_owned()));
            }
            if !tick.busy && tick.requests == 0 {
                return drawn;
            }
        }
    }
    // The same, each with why it was not kept: what a test that counts them says when it fails.
    pub fn memos_lowered_for(&mut self) -> Vec<String> {
        let scopes = self.app_mut().inner.scopes.borrow();
        let said = scopes.anew.iter().map(|(id, why)| format!("{id}: {why}"));
        said.collect()
    }
    // The memos the last frame the view rendered kept from the frame before, by id, in the
    // order it reached them: a memo kept inside a kept one stands in it, unnamed here.
    pub fn memos_kept(&mut self) -> Vec<String> {
        let scopes = self.app_mut().inner.scopes.borrow();
        scopes.kept.iter().map(ToString::to_string).collect()
    }
    /// The ticks the last `simulate_*`, `run_until_parked` or `tick` ran,
    /// in order.
    pub fn reports(&self) -> &[TickReport] {
        &self.reports
    }
    pub(crate) fn app_mut(&mut self) -> &mut App {
        self.driver.as_mut().expect("open a view first").app_mut()
    }
    /// Runs `f` on `entity` (the open view, or a child it built) between
    /// ticks, as a listener would. It does not tick: what it changes renders
    /// on the next tick, after a `cx.notify()`.
    pub fn update<T: 'static, R>(
        &mut self,
        entity: &Entity<T>,
        f: impl FnOnce(&mut T, &mut Window, &mut Context<T>) -> R,
    ) -> R {
        let app = self.app_mut();
        let mut window = app.window();
        entity.update_in_window(app, &mut window, f)
    }
    fn fresh_app(&self) -> App {
        let mut app = App::for_driver();
        for (kind, value) in &self.globals {
            app.set_shared_global(*kind, value.clone());
        }
        app
    }
    /// Set a global before opening a view, or rerender the current view with it.
    pub fn set_global<G: gpui::Global>(&mut self, global: G) {
        let kind = std::any::TypeId::of::<G>();
        let global: std::rc::Rc<dyn std::any::Any> = std::rc::Rc::new(global);
        self.globals.insert(kind, global.clone());
        if let Some(driver) = &mut self.driver {
            let app = driver.app_mut();
            app.set_shared_global(kind, global);
            app.notify();
            self.run_until_parked();
        }
    }
    pub fn run_until_parked(&mut self) {
        self.run(Vec::new());
    }
    /// Sends `event` as the host would and ticks until the view parks: the
    /// floor every `simulate_*` stands on.
    pub fn simulate_event(&mut self, event: Event) {
        self.run(vec![event]);
    }
    /// Exactly one tick: `events`, after the answers the host owes from the
    /// last one.
    pub fn tick(&mut self, events: Vec<Event>) -> TickReport {
        let report = self.step(events);
        self.reports = vec![report];
        report
    }
    pub fn opens_in_one_move(&mut self, is_last_first: bool) {
        let told = self.host.take_events();
        let mut is_busy = self.tick(told).busy;
        let mut answers = std::collections::VecDeque::new();
        let mut opened: Option<(usize, Vec<String>)> = None;
        loop {
            assert!(
                !self.fills_its_body(),
                "a root as tall as its body takes all the height a card may have, whatever it shows"
            );
            let drawn = (super::shapes(self.root()), self.texts());
            match &opened {
                Some(opened) => assert_eq!(&drawn, opened, "what stands below it moved again"),
                None if drawn.1.is_empty() => {}
                None => opened = Some(drawn),
            }
            answers.extend(self.host.take_events());
            let is_settled = answers.is_empty() && !is_busy;
            if is_settled {
                break;
            }
            let lands = match is_last_first {
                true => answers.pop_back(),
                false => answers.pop_front(),
            };
            is_busy = self.tick(lands.into_iter().collect()).busy;
        }
        assert!(opened.is_some(), "it opens: {:?}", self.texts());
    }
    fn fills_its_body(&self) -> bool {
        let style = self.root().style().and_then(|id| self.styles.get(id));
        let whole: gpui::Length = gpui::relative(1.).into();
        style.is_some_and(|style| style.size.height == Some(whole))
    }
    fn run(&mut self, mut events: Vec<Event>) {
        self.reports.clear();
        loop {
            let report = self.step(std::mem::take(&mut events));
            self.reports.push(report);
            if !report.busy && !self.host.owes_events() {
                return;
            }
        }
    }
    fn step(&mut self, events: Vec<Event>) -> TickReport {
        assert!(
            !events.iter().any(is_a_click_by_a_hold),
            "the app tells a finger's hold as an aux click and never as a click: hold with \
             `simulate_aux_click`"
        );
        let mut owed = self.host.take_events();
        owed.extend(events);
        if self.undrawn != self.told_undrawn {
            self.told_undrawn = self.undrawn;
            let drawn = !self.undrawn;
            owed.insert(0, Event::Drawn { drawn });
        }
        let driver = self.driver.as_mut().expect("open a view first");
        let by_a_head = self.host.only_heads(&owed);
        let (renders, spent) = (driver.renders(), driver.spent());
        let ticked = std::time::Instant::now();
        let (frame, bytes, encode) = driver.tick(owed);
        let whole = ticked.elapsed();
        let rendered = driver.renders() > renders;
        assert!(
            !(by_a_head && rendered && frame.unchanged && frame.requests.is_empty()),
            "a block moved nothing the view shows, and the view drew again: notify only when it \
             does (README, \"When a view renders, and who decides\")"
        );
        let now = driver.spent();
        let held_to = HeldTo {
            touch: self.touch,
            faint: driver.app_mut().global::<crate::Theme>().faint,
            dense: driver.app_mut().inner.scopes.borrow().dense(),
            fits: self.fits,
        };
        let is_moved = moves_the_tree(&frame);
        self.ticks += 1;
        let host = driver.host();
        let typed_in = self.typing_in().or(self.typed_in.take());
        let left = self.tree.as_ref().filter(|_| is_moved);
        let dialog_with_focus = left.and_then(|root| focus::trap(root, self.focus.as_ref()));
        let stood = match (left, &self.focus) {
            (Some(root), Some(_)) => focus::order(root, &self.styles),
            _ => Vec::new(),
        };
        let mut hosted = Frame {
            styles: frame.styles.clone(),
            root: frame.root.clone(),
            tooltip_responses: frame.tooltip_responses.clone(),
            ..Frame::default()
        };
        assert_taken_whole(wire::sanitize(&mut hosted, &mut self.styles));
        if let Some(root) = &frame.root {
            self.tree = Some(root.clone());
        } else if !frame.patches.is_empty() {
            assert_taken_whole(take_patches(
                self.tree.as_mut().expect("patch needs previous tree"),
                frame.patches.clone(),
                &self.styles,
            ));
        }
        self.host.accept(&frame, &host, self.tree.as_ref());
        assert_frame_accessible(None, &frame.tooltip_responses);
        super::assert_frame_repeats_paint(None, &frame.tooltip_responses, &self.styles);
        if is_moved | (self.held_to.as_ref() != Some(&held_to)) {
            self.judge(held_to);
        }
        let report = TickReport {
            rendered,
            nodes: self.nodes,
            patches: frame.patches.len(),
            bytes,
            requests: frame.requests.len(),
            busy: frame.busy,
            lowered: now.lowered - spent.lowered,
            render: now.render - spent.render,
            lower: now.lower - spent.lower,
            diff: now.diff - spent.diff,
            encode,
            whole,
        };
        self.move_focus(&frame, dialog_with_focus, &stood, typed_in);
        let mut told = Vec::new();
        if is_moved {
            told.extend(self.adopt());
            self.forget_sensors();
        }
        told.extend(self.replace(&frame));
        told.extend(self.focus_told());
        self.host.owe(told);
        self.frame = frame;
        report
    }
    /// Holds the tree the host shows to its rules.
    fn judge(&mut self, held_to: HeldTo) {
        let (tree, styles) = (self.tree.as_ref(), &self.styles);
        assert_frame_accessible(tree, &[]);
        super::assert_frame_repeats_paint(tree, &[], styles);
        let eased = super::eased_lengths(tree, styles);
        super::assert_lengths_ease(&self.eased, &eased);
        self.eased = eased;
        self.played.frame(tree, styles);
        self.nodes = tree.map_or(0, Node::count);
        if let Some(tree) = tree {
            super::assert_widths_stand_in_rows(tree, styles);
            super::assert_boxes_leave_the_wheel(tree, styles);
            super::assert_sensors_have_a_height(tree, styles);
            super::assert_words_seen(tree, styles, held_to.faint);
            super::assert_controls_show_their_names(tree, styles);
        }
        if let (true, Some(tree)) = (held_to.touch, tree) {
            super::assert_rows_tick(tree, styles);
            super::assert_rows_alike(tree, styles);
            super::assert_one_more_in_a_title_row(tree);
        }
        if let (Some((width, ladder)), Some(tree)) = (&held_to.fits, tree) {
            super::assert_fits(tree, styles, &held_to.dense, *width, ladder);
        }
        self.held_to = Some(held_to);
    }
    fn typing_in(&self) -> Option<TypedIn> {
        let Some(Focus::Path(path)) = &self.focus else {
            return None;
        };
        let document = self.fields.get(path)?.generation;
        let path = path.clone();
        Some(TypedIn { path, document })
    }
    fn adopt(&mut self) -> Vec<Event> {
        let mut shown = Vec::new();
        if let Some(root) = &self.tree {
            super::chain(root, &mut |chain| {
                if let Node::Field {
                    generation,
                    revision,
                    value,
                    cursor,
                    tokens,
                    marks,
                    on_change,
                    ..
                } = chain.last().unwrap()
                {
                    let frame = HostField {
                        generation: *generation,
                        text: value.clone(),
                        tokens: tokens.to_vec(),
                        marks: marks.to_vec(),
                        view_marks: marks.to_vec(),
                        view_revision: *revision,
                        cursor: *cursor,
                        edits: Vec::new(),
                        steps: undo::Steps::default(),
                    };
                    shown.push((super::authored_path(chain), frame, *cursor, *on_change));
                }
                false
            });
        }
        let mut held = std::mem::take(&mut self.fields);
        let mut told = Vec::new();
        for (path, mut frame, cursor, on_change) in shown {
            let field = match held.remove(&path) {
                Some(mut held) if held.generation == frame.generation => {
                    if held.view_marks != frame.view_marks {
                        let since = held.edits_after(frame.view_revision);
                        held.marks = wire::carry_marks(&frame.view_marks, since);
                        held.view_marks = frame.view_marks;
                    }
                    held
                }
                Some(held) => {
                    if let Some(handler) = on_change.filter(|_| held.text != frame.text) {
                        let change = frame.change(
                            &mut self.text_revision,
                            None,
                            cursor,
                            wire::ChangedBy::View,
                        );
                        told.push(Event::Text { handler, change });
                    }
                    frame
                }
                None => frame,
            };
            self.fields.insert(path, field);
        }
        told
    }
    fn forget_sensors(&mut self) {
        if self.sensors.is_empty() {
            return;
        }
        let mut shown = std::collections::HashSet::new();
        if let Some(root) = &self.tree {
            super::chain(root, &mut |chain| {
                if matches!(chain.last(), Some(Node::Sensor { .. })) {
                    shown.insert(super::authored_path(chain));
                }
                false
            });
        }
        self.sensors.retain(|path, _| shown.contains(path));
    }
    fn move_focus(
        &mut self,
        frame: &Frame,
        dialog_with_focus: Option<Vec<wire::ElementIdWire>>,
        stood: &[focus::Stand],
        typed_in: Option<TypedIn>,
    ) {
        let Some(root) = self.tree.as_ref() else {
            return;
        };
        let open = focus::open_dialogs(root);
        for opener in self.dialog_openers.values_mut() {
            if let Some(lost) = opener.take_if(|opener| opener.chain(root).is_none()) {
                *opener = focus::left_to(stood, &lost, root, &self.styles);
            }
        }
        if let Some(closed) = dialog_with_focus.filter(|dialog| !open.contains(dialog)) {
            self.focus = self.dialog_openers.remove(&closed).flatten();
        }
        self.dialog_openers
            .retain(|dialog, _| open.contains(dialog));
        let opened: Vec<_> = (open.into_iter())
            .filter(|dialog| !self.dialog_openers.contains_key(dialog))
            .collect();
        for dialog in &opened {
            self.dialog_openers
                .insert(dialog.clone(), self.focus.clone());
        }
        for request in &frame.requests {
            let is_a_widgets =
                request.kind == <crate::methods::HostWidget as crate::methods::Method>::KIND;
            let command = is_a_widgets
                .then(|| wire::decode::<wire::WidgetCommand>(&request.payload).ok())
                .flatten();
            let moved = command.and_then(|command| {
                Focus::moved_by(&command, root, &self.styles, self.focus.as_ref())
            });
            self.focus = moved.or(self.focus.take());
        }
        for dialog in &opened {
            let held = self.focus.as_ref();
            if let Some(entered) = focus::entered(root, &self.styles, dialog, held, self.touch) {
                self.focus = Some(entered);
            }
        }
        if let Some(lost) = self.focus.take_if(|focus| focus.chain(root).is_none()) {
            let is_the_lost = |field: &TypedIn| lost == Focus::Path(field.path.clone());
            if let Some(field) = typed_in.filter(is_the_lost) {
                field.assert_stays(root);
            }
            let heir = focus::left_to(stood, &lost, root, &self.styles);
            self.focus = heir.filter(|heir| self.by_key || !heir.is_field(root));
        }
    }

    /// The last frame, as the host received it: no tree when it sent
    /// patches or nothing changed ([`root`](Self::root) is the tree).
    pub fn last_frame(&self) -> &Frame {
        &self.frame
    }
    pub fn texts(&self) -> Vec<String> {
        texts(self.tree.as_ref())
    }
    pub fn has_text(&self, text: &str) -> bool {
        self.texts().iter().any(|shown| shown == text)
    }
    pub fn reading(&self) -> Vec<String> {
        super::reading(self.root())
    }
    pub fn is_reading(&self, said: &str) -> bool {
        self.reading().iter().any(|reading| reading == said)
    }
    pub fn heard(&self) -> Vec<String> {
        super::heard(self.root(), &self.styles)
    }
    pub fn left_in_english(&self, given: &[&str]) -> Vec<String> {
        super::left_in_english(self.root(), given)
    }
    pub fn cut(&self) -> Vec<String> {
        super::cut(self.root(), &self.styles)
    }
    pub fn lies_over_content(&self, key: &str) -> bool {
        super::lies_over_content(self.root(), &self.styles, key)
    }
    /// What presses were answered with in place ([`design::Answers`](crate::design::Answers)): the
    /// words of each mark the host plays once over its control, and which of the view's answers it
    /// is. A mark is in the tree unseen once it has played, so [`has_text`](Self::has_text) cannot
    /// tell of one. A mark that came together with the control it stands on is not here: the host
    /// plays none that joins what was not drawn before it.
    pub fn answers(&self) -> Vec<(u64, &str)> {
        self.played.answers(self.root(), &self.styles)
    }
    /// The style table of the tree the host holds: `cx.styles()[id]` is
    /// the style a node, or one of its conditional styles, names.
    pub fn styles(&self) -> &wire::Styles {
        &self.styles
    }
    /// The ids each press [`design::dense`](crate::design::dense) marked is
    /// filed under, in the tree the view last lowered: what
    /// [`assert_fits`](super::assert_fits) takes beside [`Self::root`] and
    /// [`Self::styles`].
    pub fn dense(&self) -> &[Vec<wire::ElementIdWire>] {
        (self.held_to.as_ref()).map_or(&[], |held_to| &held_to.dense)
    }
    /// The base style of the node under `key`, which must be in the tree
    /// and carry one.
    pub fn style(&self, key: &str) -> &gpui::StyleRefinement {
        let id = self
            .node(key)
            .style()
            .unwrap_or_else(|| panic!("{key:?} carries no style"));
        &self.styles[id]
    }
    pub fn find(&self, key: &str) -> Option<&Node> {
        chain_to(self.tree.as_ref()?, key).and_then(|chain| chain.last().copied())
    }
    /// The node under `key`, which must be in the tree; read it through
    /// its accessors (`style()`, `interactivity()`, `text()`,
    /// `children()`).
    pub fn node(&self, key: &str) -> &Node {
        self.find(key)
            .unwrap_or_else(|| panic!("no node {key:?} in {:?}", self.keys()))
    }
    fn sheet_detents(&self, key: &str) -> &[f32] {
        let Node::Sheet { detents, .. } = self.node(key) else {
            panic!("{key:?} is not a sheet");
        };
        detents
    }
    pub fn assert_anchored(&self, key: &str, corner: wire::Anchor, at: [f32; 2]) {
        let chain = self.chain(key);
        let found = chain.iter().rev().find_map(|node| match node {
            Node::Anchored {
                anchor, position, ..
            } => Some((*anchor, *position)),
            _ => None,
        });
        assert_eq!(found, Some((corner, Some(at))), "{key}");
    }
    pub fn assert_fitted_sheet(&self, key: &str) {
        assert!(self.sheet_detents(key).is_empty(), "{key}");
    }
    pub fn assert_steady_sheet(&self, key: &str) {
        assert_eq!(self.sheet_detents(key), [0.85], "{key}");
    }
    /// The role, aria, focus and routes of the node `key` names, which
    /// must be one of the kinds that carry them.
    pub fn interactivity(&self, key: &str) -> &Interactivity {
        match self.node(key) {
            node @ (Node::Container(_)
            | Node::UniformList { .. }
            | Node::List { .. }
            | Node::ResizeHandle { .. }
            | Node::Image { .. }
            | Node::Svg { .. }) => node.interactivity().unwrap_or(Interactivity::none()),
            _ => panic!("{key:?} carries no interactivity"),
        }
    }
    /// The node that holds the keyboard, if any does.
    pub fn focused(&self) -> Option<&Node> {
        let chain = self.focus.as_ref()?.chain(self.tree.as_ref()?)?;
        chain.last().copied()
    }
    /// The whole tree the host shows.
    pub fn root(&self) -> &Node {
        self.tree.as_ref().expect("view has a tree")
    }
    fn keys(&self) -> Vec<String> {
        keys(self.tree.as_ref())
    }
    fn chain(&self, key: &str) -> Vec<&Node> {
        chain_to(self.root(), key).unwrap_or_else(|| panic!("no node {key:?} in {:?}", self.keys()))
    }
    /// The tree the host shows and the styles it names, as the one frame a
    /// host takes on a fresh mount. A screen export writes it as JSON,
    /// which `ducktape-app --render-tree` draws.
    pub fn whole_frame(&self) -> Frame {
        let mut root = self.root().clone();
        let mut styles = wire::Interner::default();
        root.for_each_mut(&mut |node| {
            node.styles_mut(&mut |id| *id = styles.intern(&self.styles[*id]))
        });
        Frame {
            styles: styles.unsent(),
            root: Some(root),
            ..Frame::default()
        }
    }
    /// [`whole_frame`](Self::whole_frame) in encoded bytes: the proxy a
    /// native test has for the fuel a render spends. (Every tick already
    /// holds the tree to the host's budgets.)
    pub fn frame_bytes(&self) -> usize {
        crate::wire::encode(&self.whole_frame()).len()
    }

    /// Puts the keyboard on `key`, as a person does by Tab or click: the
    /// node must be able to hold it (`focusable`, a tracked focus handle, a
    /// text field).
    pub fn simulate_focus(&mut self, key: &str) {
        let chain = self.chain(key);
        assert!(
            focus::holds_focus(chain.last().unwrap()),
            "{key:?} cannot hold focus: it is not focusable, tracks no focus handle, and is \
             no text field"
        );
        self.focus = Some(Focus::at(&chain));
        self.tell_focus();
    }
    /// Tab (`forward`) or Shift-Tab, as the host moves the keyboard for
    /// it: to the next Tab stop in document order, kept inside an open
    /// dialog.
    pub fn simulate_tab(&mut self, forward: bool) {
        self.by_key = true;
        self.focus = focus::tab(self.root(), &self.styles, self.focus.as_ref(), forward);
        self.tell_focus();
    }
    /// `keystroke` (gpui's words: `"shift-left"`) goes down while `key`
    /// holds the keyboard or contains the node that does. The host sends
    /// it down the focus path to every capture listener, root first, then
    /// up it to every key listener, focused node first, until a node
    /// consumes it ([`consumed_at`]): an open overlay's layer turns Escape
    /// into its dismiss there. A node off the focus path never hears it,
    /// and the test fails instead.
    pub fn simulate_key_down(&mut self, key: &str, keystroke: &str) {
        self.by_key = true;
        let at_micros = micros(self.input_clock);
        let key_os = match self.command_keys {
            true => gpui::OperatingSystem::Mac,
            false => gpui::OperatingSystem::Unknown,
        };
        let event = gpui::KeyDownEvent {
            keystroke: keystroke_of(keystroke),
            is_held: false,
            prefer_character_input: false,
        };
        let typing = matches!(self.focused(), Some(Node::Field { .. }));
        let own = (self.focused().and_then(Node::interactivity))
            .map(|focused| [focused.capture_key_down, focused.on_key_down]);
        let events = self.along_focus(
            key,
            |i| i.capture_key_down,
            |i| i.on_key_down,
            |handler, phase| Event::KeyDown {
                handler,
                phase,
                event: wire::interactivity::KeyDown {
                    at_micros,
                    inside: !own.is_some_and(|own| own.contains(&Some(handler))),
                    typing,
                    ..(&event).into()
                },
            },
            |chain| consumed_at(chain, &event.keystroke, key_os),
        );
        self.run(events);
    }
    /// `keystroke` comes up, down the same path as
    /// [`simulate_key_down`](Self::simulate_key_down).
    pub fn simulate_key_up(&mut self, key: &str, keystroke: &str) {
        let at_micros = micros(self.input_clock);
        let event = gpui::KeyUpEvent {
            keystroke: keystroke_of(keystroke),
        };
        let events = self.along_focus(
            key,
            |i| i.capture_key_up,
            |i| i.on_key_up,
            |handler, phase| Event::KeyUp {
                handler,
                phase,
                event: wire::interactivity::KeyUp {
                    at_micros,
                    ..(&event).into()
                },
            },
            |_| None,
        );
        self.run(events);
    }
    /// The modifier keys change while `key` holds the keyboard or contains
    /// the node that does: every listener up the focus path hears it.
    pub fn simulate_modifiers_changed(&mut self, key: &str, event: gpui::ModifiersChangedEvent) {
        let at_micros = micros(self.input_clock);
        let events = self.along_focus(
            key,
            |_| None,
            |i| i.on_modifiers_changed,
            |handler, _| Event::ModifiersChanged {
                handler,
                event: wire::interactivity::ModifiersChanged {
                    at_micros,
                    ..(&event).into()
                },
            },
            |_| None,
        );
        self.run(events);
    }
    fn along_focus(
        &self,
        key: &str,
        capture: fn(&Interactivity) -> Option<u32>,
        bubble: fn(&Interactivity) -> Option<u32>,
        event: impl Fn(u32, DispatchPhase) -> Event,
        reach: impl Fn(&[&Node]) -> Option<(usize, Option<Event>)>,
    ) -> Vec<Event> {
        let root = self.root();
        let focused = self.focus.as_ref().and_then(|focus| focus.chain(root));
        let Some(chain) = focused
            .as_ref()
            .filter(|chain| chain.iter().any(|node| node.key() == Some(key)))
        else {
            panic!(
                "the host refuses this key: {key:?} is not on the focus path ({}); keys reach \
                 only the focused node and its ancestors: `simulate_focus` it or click it first",
                match focused.as_ref().map(|chain| chain.last().unwrap()) {
                    Some(node) =>
                        format!("focus is at {:?}", node.key().unwrap_or("a nameless node")),
                    None => "nothing has focus".into(),
                }
            )
        };
        let stopped = reach(chain);
        let (from, made) = stopped.clone().unwrap_or((0, None));
        let mut events = along(chain, from, capture, bubble, event);
        events.extend(made);
        assert!(
            !events.is_empty() || stopped.is_some(),
            "nothing on the focus path through {key:?} listens for it"
        );
        events
    }

    /// A hand's press of the button whose key, label or accessible name is
    /// `name`: its click and, as gpui passes a click out, the click of every
    /// node around it up to where the host stops it ([`click_stops_at`]),
    /// after the press put the keyboard on it or on the innermost node around
    /// it that can hold it.
    pub fn simulate_click(&mut self, name: &str) {
        self.simulate_clicks(name, 1);
    }
    pub fn simulate_click_at(&mut self, name: &str, (x, y): (f32, f32)) {
        let mut click = clicked_by_hand(1, gpui::Modifiers::default());
        if let gpui::ClickEvent::Mouse(press) = &mut click {
            let at = gpui::point(gpui::px(x), gpui::px(y));
            press.down.position = at;
            press.up.position = at;
        }
        self.click_named(name, click);
    }
    pub fn simulate_click_with(&mut self, name: &str, modifiers: gpui::Modifiers) {
        self.click_named(name, clicked_by_hand(1, modifiers));
    }
    /// Enter on the button `name`, which holds the keyboard: its click, and
    /// no click of a node around it, since the host gives a key's click to
    /// the node with the keyboard alone.
    pub fn simulate_enter(&mut self, name: &str) {
        let press = gpui::KeyboardClickEvent {
            button: gpui::KeyboardButton::Enter,
            bounds: gpui::Bounds::default(),
        };
        self.click_named(name, gpui::ClickEvent::Keyboard(press));
    }
    pub fn simulate_clicks(&mut self, name: &str, count: usize) {
        self.click_named(name, clicked_by_hand(count, gpui::Modifiers::default()));
    }
    fn click_named(&mut self, name: &str, click: gpui::ClickEvent) {
        let Some(chain) = button(self.root(), name) else {
            panic!("no button {name:?} in {:?}", self.texts());
        };
        let opened = opens_by_itself(&chain, &click, self.command_keys);
        let events = clicks(&chain, &click, opened.as_ref().map(|(at, _)| *at));
        let pressed = focus::pressed(&chain);
        self.host_opened.extend(opened.map(|(_, link)| link));
        self.by_key = matches!(click, gpui::ClickEvent::Keyboard(_));
        self.press(pressed);
        self.run(events);
    }
    /// What the host opened by itself, in order: the address of what was pressed with the secondary key
    /// held, where the element that hears the click says one. The view heard nothing of the press.
    pub fn opened_by_the_host(&self) -> &[String] {
        &self.host_opened
    }
    /// A press of a mouse button other than the primary on `key`.
    pub fn simulate_aux_click(&mut self, key: &str) {
        let chain = self.chain(key);
        let handler = route(&chain, key, "aux click", |i| i.on_aux_click);
        let event = Event::AuxClick {
            handler,
            event: (&clicked_by_hand(1, gpui::Modifiers::default())).into(),
        };
        let pressed = focus::pressed(&chain);
        self.press(pressed);
        self.run(vec![event]);
    }
    /// A mouse button goes down on `key`: down the chain to it and back up,
    /// from the deepest node that occludes what is behind it (gpui's hit
    /// test ends there, so the nodes around it are not under the pointer),
    /// and to every node outside it that listens for a press outside. The
    /// press puts the keyboard where [`simulate_click`](Self::simulate_click)
    /// does.
    pub fn simulate_mouse_down(&mut self, key: &str, event: gpui::MouseDownEvent) {
        let chain = self.chain(key);
        let events = downs(self.root(), &chain, &chain, &event);
        let pressed = focus::pressed(&chain);
        let clicks = event.button == gpui::MouseButton::Left;
        self.pressed_on = clicks.then(|| super::authored_path(&chain));
        self.press(pressed);
        self.run(events);
    }
    /// A mouse button comes up on `key`, as
    /// [`simulate_mouse_down`](Self::simulate_mouse_down) went down.
    pub fn simulate_mouse_up(&mut self, key: &str, event: gpui::MouseUpEvent) {
        let pressed_on = self.pressed_on.take().unwrap_or_default();
        let chain = self.chain(key);
        let takes_the_click = |at: &usize| {
            let consumes = (chain[*at].interactivity()).is_some_and(|i| i.consumes_click);
            consumes && pressed_on.starts_with(&super::authored_path(&chain[..=*at]))
        };
        let clicked = (0..chain.len()).rev().find(takes_the_click);
        let hears_from = clicked.map_or(0, |at| at + 1);
        let events = ups(self.root(), &chain, hears_from, &event);
        self.run(events);
    }
    pub fn simulate_press(&mut self, name: &str) {
        let chain = self.pressable(name);
        let told = press_of(self.root(), &chain, &chain);
        self.press_whole(told);
    }
    /// A hand's whole press of the button or field `name` where a view draws
    /// it over `behind`, a node that is not around it: gpui gives a press to
    /// everything under the pointer, so `behind` hears it too unless `name`,
    /// or a node around it alone, keeps the mouse from what is behind.
    pub fn simulate_press_over(&mut self, behind: &str, name: &str) {
        let front = self.pressable(name);
        let behind = self.chain(behind);
        let both = front.iter().zip(&behind);
        let shared = both.take_while(|(a, b)| std::ptr::eq(**a, **b)).count();
        let under: Vec<&Node> = behind.iter().chain(&front[shared..]).copied().collect();
        let hears = match press_stops_at(&front) < shared {
            true => &under,
            false => &front,
        };
        let told = press_of(self.root(), hears, &under);
        self.press_whole(told);
    }
    fn pressable(&self, name: &str) -> Vec<&Node> {
        let found = button(self.root(), name).or_else(|| input(self.root(), name));
        found.unwrap_or_else(|| panic!("no button or field {name:?} in {:?}", self.texts()))
    }
    fn press_whole(&mut self, (pressed, events): (Option<Focus>, Vec<Event>)) {
        self.by_key = false;
        self.press(pressed);
        for event in events {
            self.run(vec![event]);
        }
    }
    /// The pointer moves over `key`: every listener up the chain hears it.
    pub fn simulate_mouse_move(&mut self, key: &str, event: gpui::MouseMoveEvent) {
        let event = wire::interactivity::MouseMove::from(&event);
        let events = self.along_chain(
            key,
            |_| None,
            |i| i.on_mouse_move,
            |handler, phase| Event::MouseMove {
                handler,
                phase,
                event,
            },
        );
        self.run(events);
    }
    pub fn simulate_press_cancel(&mut self, key: &str) {
        let chain = self.chain(key);
        let handler = route(&chain, key, "press cancel", |i| i.on_press_cancel);
        self.run(vec![Event::PressCancel { handler }]);
    }
    /// The pointer leaves `key`.
    pub fn simulate_mouse_exit(&mut self, key: &str, event: gpui::MouseExitEvent) {
        let chain = self.chain(key);
        let event = Event::MouseExit {
            handler: route(&chain, key, "mouse exit", |i| i.on_mouse_exit),
            phase: DispatchPhase::Bubble,
            event: (&event).into(),
        };
        self.run(vec![event]);
    }
    /// A force press on `key`, down the chain and back up.
    pub fn simulate_mouse_pressure(&mut self, key: &str, event: gpui::MousePressureEvent) {
        let event = wire::interactivity::MousePressure::from(&event);
        let events = self.along_chain(
            key,
            |i| i.capture_mouse_pressure,
            |i| i.on_mouse_pressure,
            |handler, phase| Event::MousePressure {
                handler,
                phase,
                event,
            },
        );
        self.run(events);
    }
    /// A wheel or trackpad scroll over `key`: every listener up the chain.
    pub fn simulate_scroll_wheel(&mut self, key: &str, event: gpui::ScrollEvent) {
        let event = wire::interactivity::ScrollWheel::from(&event);
        let events = self.along_chain(
            key,
            |_| None,
            |i| i.on_scroll_wheel,
            |handler, phase| Event::ScrollWheel {
                handler,
                phase,
                event,
            },
        );
        self.run(events);
    }
    /// A pinch over `key`, down the chain and back up.
    pub fn simulate_pinch(&mut self, key: &str, event: gpui::PinchEvent) {
        let event = wire::interactivity::Pinch::from(&event);
        let events = self.along_chain(
            key,
            |i| i.capture_pinch,
            |i| i.on_pinch,
            |handler, phase| Event::Pinch {
                handler,
                phase,
                event,
            },
        );
        self.run(events);
    }
    /// The pointer enters (`true`) or leaves `key`: its hover listener, and
    /// on entering, its tooltip's request.
    pub fn simulate_hover(&mut self, key: &str, hovered: bool) {
        let interactivity = self.interactivity(key);
        let mut events: Vec<Event> = interactivity
            .on_hover
            .map(|handler| Event::Hover { handler, hovered })
            .into_iter()
            .collect();
        if hovered && let Some(tooltip) = &interactivity.tooltip {
            events.push(Event::TooltipRequest {
                request: tooltip.request,
                character_index: None,
            });
        }
        assert!(
            !events.is_empty(),
            "{key:?} has no hover route and no tooltip"
        );
        self.run(events);
    }
    /// A dragged file leaves `key`.
    pub fn simulate_file_drop_exit(&mut self, key: &str) {
        let handler = route(&self.chain(key), key, "file drop exit", |i| {
            i.on_file_drop_exit
        });
        self.run(vec![Event::FileDropExit { handler }]);
    }
    pub fn simulate_file_drop(&mut self, key: &str, files: Vec<crate::methods::Picked>) {
        let chain = self.chain(key);
        let mut under = chain[press_stops_at(&chain)..].iter().rev();
        let handler = under
            .find_map(|node| node.interactivity().and_then(|i| i.on_file_drop))
            .unwrap_or_else(|| panic!("files let go over {key:?} reach nothing that takes them"));
        self.run(vec![Event::FileDrop { handler, files }]);
    }
    fn along_chain(
        &self,
        key: &str,
        capture: fn(&Interactivity) -> Option<u32>,
        bubble: fn(&Interactivity) -> Option<u32>,
        event: impl Fn(u32, DispatchPhase) -> Event,
    ) -> Vec<Event> {
        let events = along(&self.chain(key), 0, capture, bubble, event);
        assert!(
            !events.is_empty(),
            "nothing on the chain to {key:?} listens for it"
        );
        events
    }
    fn press(&mut self, pressed: Option<Focus>) {
        if pressed.is_some() {
            self.focus = pressed;
            let told = self.focus_told();
            self.host.owe(told);
        }
    }
    fn tell_focus(&mut self) {
        let told = self.focus_told();
        if !told.is_empty() {
            self.run(told);
        }
    }
    fn focus_told(&mut self) -> Vec<Event> {
        let Some(root) = &self.tree else {
            return Vec::new();
        };
        let within = focus::within(root, self.focus.as_ref());
        let told = focus::told(root, &self.focused_within, &within);
        self.focused_within = within;
        told
    }

    /// The text the host holds in the field with key or placeholder `name`:
    /// what the reader sees, whether or not the view rendered since.
    pub fn field_text(&self, name: &str) -> Option<String> {
        let chain = input(self.root(), name)?;
        let held = self.fields.get(&super::authored_path(&chain))?;
        Some(held.text.clone())
    }

    pub fn simulate_slide_to(&mut self, name: &str) {
        const LONG: f32 = 400.;
        self.simulate_bounds(&format!("{name}-room"), (0., 0.), (LONG, 44.));
        self.run_until_parked();
        let grip = format!("{name}-grip");
        if self.find(&grip).is_some() {
            self.simulate_drag(&grip, f64::from(LONG), 0.);
            self.run_until_parked();
            self.simulate_release(&grip);
            return self.run_until_parked();
        }
        let phases = [
            (gpui::TouchPhase::Started, 0.),
            (gpui::TouchPhase::Moved, LONG),
            (gpui::TouchPhase::Ended, 0.),
        ];
        for (phase, by) in phases {
            self.simulate_pan(name, phase, by);
        }
    }

    pub fn simulate_pan(&mut self, name: &str, phase: gpui::TouchPhase, by: f32) {
        let event = gpui::ScrollEvent {
            delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(by), gpui::px(0.))),
            touch_phase: phase,
            ..Default::default()
        };
        self.simulate_scroll_wheel(name, event);
        self.run_until_parked();
    }

    /// The field with key or placeholder `name` now reads `text`: the
    /// host's engine took the typing into the text it holds and says so,
    /// caret at the end.
    pub fn simulate_input(&mut self, name: &str, text: &str) {
        let Some(chain) = input(self.root(), name) else {
            panic!("no input {name:?} in {:?}", self.texts());
        };
        let Some(Node::Field { on_change, .. }) = chain.last() else {
            unreachable!()
        };
        let Some(handler) = *on_change else {
            panic!("field {name:?} hears no change");
        };
        let held = self
            .fields
            .get_mut(&super::authored_path(&chain))
            .expect("the host holds every field of its tree");
        let typed = wire::changed_span(&held.text, text).map(|(range, text)| wire::TakenEdit {
            range,
            text: text.to_owned(),
            token: None,
        });
        let typed: Vec<wire::TakenEdit> = typed.into_iter().collect();
        let caret = wire::TextRange::caret(text.len());
        let change = held.makes(
            &mut self.text_revision,
            &typed,
            caret,
            wire::ChangedBy::Hand,
        );
        let event = Event::Text { handler, change };
        self.run(vec![event]);
    }
    fn replace(&mut self, frame: &Frame) -> Vec<Event> {
        let Some(root) = self.tree.take() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for request in &frame.requests {
            if request.kind != <crate::methods::HostWidget as crate::methods::Method>::KIND {
                continue;
            }
            let Ok(command) = wire::decode::<wire::WidgetCommand>(&request.payload) else {
                continue;
            };
            if let wire::WidgetCommand::SelectAll { target } = &command {
                events.extend(self.selects(&root, target, |text| wire::TextRange {
                    start: 0,
                    end: text.len() as u32,
                }));
                continue;
            }
            let (target, cursor, len) = match &command {
                wire::WidgetCommand::Replace {
                    target,
                    range,
                    text,
                    cursor,
                    ..
                } => (target, Some((*range, *cursor)), text.len()),
                wire::WidgetCommand::TakeIn { target, .. } => (target, None, 0),
                _ => continue,
            };
            let Some((generation, revision)) = command.read_at() else {
                continue;
            };
            let Some(chain) = Focus::Path(target.clone()).chain(&root) else {
                panic!("an edit of a field that is not in the tree: {target:?}");
            };
            let Some(Node::Field {
                on_change: Some(handler),
                ..
            }) = chain.last()
            else {
                panic!("an edit of no field that hears changes: {target:?}");
            };
            let held = self
                .fields
                .get_mut(target)
                .expect("the host holds every field of its tree");
            if generation != held.generation {
                continue;
            }
            let since: Vec<wire::Edit> = held.edits_after(revision).collect();
            let taken = command.comes_to(&held.text, &since);
            let edits = undo::one_by_one(&taken);
            let place = |at: u32| edits.iter().fold(at, |at, edit| edit.map(at));
            let caret = match cursor {
                Some((range, cursor)) => {
                    wire::rebase(range, len, cursor, since.iter().copied()).cursor
                }
                None => wire::TextRange {
                    start: place(held.cursor.start),
                    end: place(held.cursor.end),
                },
            };
            let words = wire::put_in(&held.text, &taken);
            let end = words.as_ref().map_or(0, |words| words.len() as u32);
            let caret = wire::TextRange {
                start: caret.start.min(end),
                end: caret.end.min(end),
            };
            let is_the_same = words.as_ref() == Some(&held.text);
            if is_the_same & (caret == held.cursor) {
                held.ends_its_typing();
                held.puts(&taken);
                continue;
            }
            let revision = &mut self.text_revision;
            let change = match cursor {
                Some(_) => {
                    held.ends_its_typing();
                    held.makes(revision, &taken, caret, wire::ChangedBy::View)
                }
                None => {
                    held.takes_in(&taken);
                    let edit = held.puts(&taken);
                    held.change(revision, edit, caret, wire::ChangedBy::View)
                }
            };
            events.push(Event::Text {
                handler: *handler,
                change,
            });
        }
        self.tree = Some(root);
        events
    }
    pub fn simulate_select(&mut self, name: &str, chosen: std::ops::Range<usize>) {
        let Some(root) = self.tree.clone() else {
            panic!("no input {name:?}: nothing is drawn");
        };
        let Some(chain) = input(&root, name) else {
            panic!("no input {name:?} in {:?}", self.texts());
        };
        let target = super::authored_path(&chain);
        let chosen = self.selects(&root, &target, |_| wire::TextRange::from(chosen));
        self.run(vec![
            chosen.expect("the host holds every field of its tree"),
        ]);
    }

    fn selects(
        &mut self,
        root: &Node,
        target: &[wire::ElementIdWire],
        chosen: impl FnOnce(&str) -> wire::TextRange,
    ) -> Option<Event> {
        let chain = Focus::Path(target.to_vec()).chain(root)?;
        let Some(Node::Field {
            on_change: Some(handler),
            ..
        }) = chain.last()
        else {
            panic!("words chosen in no field that hears changes: {target:?}");
        };
        let held = self.fields.get_mut(target)?;
        held.ends_its_typing();
        let chosen = chosen(&held.text);
        let change = held.change(&mut self.text_revision, None, chosen, wire::ChangedBy::Hand);
        Some(Event::Text {
            handler: *handler,
            change,
        })
    }

    /// The field with key or placeholder `name` is submitted (Enter).
    pub fn simulate_submit(&mut self, name: &str) {
        let Some(Node::Field { on_submit, .. }) = self.input(name) else {
            unreachable!()
        };
        let Some(message) = on_submit else {
            panic!("input {name:?} has no submit route");
        };
        self.run(vec![Event::Message(*message)]);
    }
    fn input(&self, name: &str) -> Option<&Node> {
        match input(self.root(), name) {
            Some(chain) => chain.last().copied(),
            None => panic!("no input {name:?} in {:?}", self.texts()),
        }
    }
    /// The clickable range at `index` of the rich text `key` is pressed.
    pub fn simulate_rich_click(&mut self, key: &str, index: usize) {
        let Node::RichText {
            on_click: Some(handler),
            clickable_ranges,
            ..
        } = self.node(key)
        else {
            panic!("{key} is not interactive rich text");
        };
        assert!(
            index < clickable_ranges.len(),
            "rich text click index out of bounds"
        );
        let event = Event::Select {
            handler: *handler,
            index: u32::try_from(index).expect("rich text click index fits the wire"),
        };
        self.run(vec![event]);
    }
    /// The words at `index` of those the rich text `key` hears aux clicks on take `click`: the second
    /// button, a held finger or the keys' ask for a menu. The nodes around the text hear none of it.
    pub fn simulate_rich_aux_click(&mut self, key: &str, index: usize, click: &gpui::ClickEvent) {
        let Node::RichText { aux_ranges, .. } = self.node(key) else {
            panic!("{key:?} is no rich text");
        };
        let Some((_, handler)) = aux_ranges.get(index) else {
            panic!("{key:?} hears aux clicks on {} ranges", aux_ranges.len());
        };
        let event = Event::AuxClick {
            handler: *handler,
            event: click.into(),
        };
        self.run(vec![event]);
    }
    /// The pointer moves to character `index` of the rich text `key`
    /// (`None`: off its text): its hover route, and over a character, its
    /// tooltip's request for that character.
    pub fn simulate_rich_hover(&mut self, key: &str, index: Option<u32>) {
        let Node::RichText {
            on_hover, tooltip, ..
        } = self.node(key)
        else {
            panic!("{key:?} is no rich text");
        };
        let mut events: Vec<Event> = on_hover
            .map(|handler| Event::RichTextHover {
                handler,
                event: wire::RichTextHover {
                    index,
                    position: gpui::Point::default(),
                    pressed_button: None,
                    modifiers: gpui::Modifiers::default(),
                },
            })
            .into_iter()
            .collect();
        if let (Some(request), Some(index)) = (tooltip, index) {
            events.push(Event::TooltipRequest {
                request: *request,
                character_index: Some(index),
            });
        }
        assert!(
            !events.is_empty(),
            "{key:?} has no hover route and no tooltip"
        );
        self.run(events);
    }
    /// The host lays the child of the sensor `name` out at `origin`, in
    /// the view's pixels, `size` wide and tall, in view. The sensor hears
    /// it as the app tells it: the first time, and when the origin or the
    /// size differs from the last it was told; the same bounds again are no
    /// event and no tick. A sensor that left the tree is forgotten, so it
    /// hears its bounds again when it is back. A test that never gives a
    /// sensor its bounds reads the frame the app draws before layout.
    pub fn simulate_bounds(&mut self, name: &str, origin: (f32, f32), size: (f32, f32)) {
        let chain = self.chain(name);
        let Some(Node::Sensor { on_bounds, .. }) = chain.last() else {
            panic!("{name:?} is no sensor");
        };
        let Some(handler) = *on_bounds else {
            panic!("sensor {name:?} has no bounds route");
        };
        let bounds = [origin.0, origin.1, size.0, size.1];
        if self.sensors.insert(super::authored_path(&chain), bounds) == Some(bounds) {
            return;
        }
        let [x, y, width, height] = bounds;
        self.run(vec![Event::Bounds {
            handler,
            x,
            y,
            width,
            height,
        }]);
    }
    /// The resize handle `name` is dragged by `dx`, `dy`.
    pub fn simulate_drag(&mut self, name: &str, dx: f64, dy: f64) {
        let Node::ResizeHandle {
            on_drag: Some(handler),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no resize handle with a drag route");
        };
        let handler = *handler;
        self.run(vec![Event::Drag { handler, dx, dy }]);
    }
    pub fn hold(&self, name: &str) -> Option<view_wire::ResizeHold> {
        match self.find(name) {
            Some(Node::ResizeHandle { hold, .. }) => *hold,
            _ => None,
        }
    }
    pub fn simulate_release(&mut self, name: &str) {
        let Node::ResizeHandle {
            on_release: Some(message),
            ..
        } = self.node(name)
        else {
            panic!("{name:?} is no resize handle with a release route");
        };
        let message = *message;
        self.run(vec![Event::Message(message)]);
    }
    /// The modal backdrop of the overlay `name` dismisses it; for a sheet,
    /// its scrim pressed or the panel dragged down.
    pub fn simulate_dismiss(&mut self, name: &str) {
        let (Node::Overlay {
            on_dismiss: Some(message),
            ..
        }
        | Node::Sheet {
            on_dismiss: Some(message),
            ..
        }) = self.node(name)
        else {
            panic!("{name:?} is no overlay or sheet with a dismiss route");
        };
        let message = *message;
        self.run(vec![Event::Message(message)]);
    }
    /// The phone's Back (its gesture or its bar), to the root's `on_back`
    /// in the tree the host holds: the view must have somewhere to go
    /// back to, else the host would have left the program and this panics.
    /// So does a view that pops its page as a visit of its own: Back from
    /// there leads to the page again, and round.
    pub fn simulate_back(&mut self) {
        let Some(handler) = self.back_handler() else {
            panic!("the root has no on_back: the host leaves the program on Back");
        };
        let before = self.host().requests::<HostNavigate>().len();
        self.run(vec![Event::Back { handler }]);
        let steps = self.host().requests::<HostNavigate>();
        let is_a_visit = |step: &Navigation| matches!(step, Navigation::Visit(_));
        assert!(
            !steps[before..].iter().any(is_a_visit),
            "Back went on as a new visit: the page the view pops is marked `visits.replaces()`"
        );
    }
    /// A tab of the page pressed. It stands picked and is no step of the window's history: Back leaves
    /// the page from any of its tabs.
    pub fn simulate_turn(&mut self, tab: &str) {
        let before = self.host().requests::<HostNavigate>().len();
        self.simulate_click(tab);
        self.run_until_parked();
        let is_picked = self.interactivity(tab).aria.selected == Some(true);
        assert!(is_picked, "{tab:?} is no tab, or its press turned none");
        let steps = self.host().requests::<HostNavigate>();
        assert!(
            steps[before..].is_empty(),
            "the tab {tab:?} was named to the window's history as {:?}: it is how its page stands \
             (`view::Stands::on`)",
            &steps[before..]
        );
    }
    /// The root's `on_back` route, when the view has somewhere to go back to.
    pub fn back_handler(&self) -> Option<u32> {
        self.root().interactivity()?.on_back
    }
    /// The device's primary pointer is a finger, or not
    /// (`Event::Pointer`): the view reads it as `window.touch()` from the
    /// frame this draws, and a replacement hears it before its first tree. The
    /// other ladder lays every node out anew, so no length is held to ease
    /// from the frame before.
    pub fn simulate_touch(&mut self, touch: bool) {
        self.touch = touch;
        self.held_to = None;
        self.eased.clear();
        if self.driver.is_some() {
            self.run(vec![Event::Pointer { touch }]);
        }
    }
    /// The host draws the pane no more, or draws it again; said before a view is opened, the pane it
    /// opens in is one the host does not draw. The view is told as the app tells it: hidden, ahead of
    /// whatever ticks it next (`run_until_parked` is such a tick); shown again, at once. So one hidden
    /// and shown again with no tick between is told neither.
    pub fn simulate_drawn(&mut self, drawn: bool) {
        self.undrawn = !drawn;
        if drawn & self.told_undrawn & self.driver.is_some() {
            self.run(Vec::new());
        }
    }
    /// The app opens a link the view shows nothing for, and the view says so over its content until
    /// the × is pressed. The link is then opened once more, so what it says stands as this returns.
    pub fn simulate_link_to_nothing(&mut self, route: &str) {
        use crate::design::{OPENS_NOTHING, nothing_opened};
        let link = self.host().stream::<crate::methods::HostRoute>();
        let said = nothing_opened(route);
        link.send(route.to_owned());
        self.run_until_parked();
        self.simulate_seconds(15);
        assert!(self.has_text(&said), "{:?}", self.texts());
        assert!(
            self.lies_over_content(OPENS_NOTHING),
            "it pushes the content"
        );
        self.simulate_click(&format!("{OPENS_NOTHING}-dismiss"));
        self.run_until_parked();
        assert!(!self.has_text(&said), "the × puts it away");
        link.send(route.to_owned());
        self.run_until_parked();
        assert!(self.has_text(&said), "the same link again says it again");
    }
    /// `seconds` pass on the clock the view follows, for as long as it follows one.
    pub fn simulate_seconds(&mut self, seconds: usize) {
        let clock = self.host().stream::<crate::methods::ClockTicks>();
        for _ in 0..seconds {
            if !clock.subscribed() {
                return;
            }
            clock.send(());
            self.run_until_parked();
        }
    }
    pub fn simulate_host_without_keys(&mut self) {
        self.keys_unsaid = true;
    }
    pub fn simulate_command_keys(&mut self, command: bool) {
        self.command_keys = command;
        self.run(vec![self.keys_in_force()]);
    }
    pub fn simulate_shortcut(&mut self, shortcut: crate::Shortcut, keys: &[&str]) {
        let keyed = shortcut.keyed(keys);
        self.shortcuts.retain(|kept| kept.which != keyed.which);
        self.shortcuts.push(keyed);
        self.run(vec![self.keys_in_force()]);
    }
    fn keys_in_force(&self) -> Event {
        Event::Keys {
            command: self.command_keys,
            shortcuts: self.shortcuts.clone(),
            mac: self.command_keys,
        }
    }
    /// The reader reads `tags`, the most wanted first: said to the view that is open, and to each opened later as it
    /// opens.
    pub fn simulate_locale(&mut self, tags: &[&str]) {
        let tags: Vec<String> = tags.iter().map(|tag| tag.to_string()).collect();
        self.languages.clone_from(&tags);
        if self.driver.is_some() {
            self.run(vec![Event::Locale { tags }]);
        }
    }
    /// Assistive technology asks the node `key` for `action`, which it
    /// advertises.
    pub fn simulate_a11y_action(
        &mut self,
        key: &str,
        action: wire::Action,
        data: Option<wire::ActionData>,
    ) {
        let Some(&(_, handler)) = self
            .interactivity(key)
            .aria
            .actions
            .iter()
            .find(|(advertised, _)| *advertised == action)
        else {
            panic!("{key:?} does not advertise {action:?}");
        };
        self.run(vec![Event::A11yAction { handler, data }]);
    }
    /// A key the field `key` claimed goes down in it: the host hands it to
    /// the view instead of editing.
    pub fn simulate_field_key(&mut self, key: &str, keystroke: &str) {
        let Node::Field {
            on_key: Some(handler),
            ..
        } = self.node(key)
        else {
            panic!("{key:?} is no field that hears keys");
        };
        let event = Event::KeyDown {
            handler: *handler,
            phase: wire::DispatchPhase::Bubble,
            event: wire::interactivity::KeyDown {
                state: (&keystroke_of(keystroke)).into(),
                repeat: false,
                prefer_character_input: false,
                at_micros: micros(self.input_clock),
                inside: false,
                typing: true,
            },
        };
        self.run(vec![event]);
    }
    /// The host switches the theme.
    pub fn simulate_theme(&mut self, dark: bool) {
        self.run(vec![Event::Theme {
            dark,
            colours: Vec::new(),
            strong: None,
        }]);
    }
    pub fn viewport(&self) -> (f32, f32) {
        self.viewport.unwrap_or(VIEWPORT)
    }
    /// The pane is `width` by `height`: what `Window::viewport_size` reads
    /// from the next frame on, sent ahead of the draw as the host sends it
    /// (a resize, a restore into another window). Before a view is opened,
    /// the pane it opens in ([`VIEWPORT`] otherwise).
    pub fn simulate_resize(&mut self, width: f32, height: f32) {
        self.viewport = Some((width, height));
        if self.driver.is_some() {
            let rem = f32::from(self.rem_size());
            self.run(vec![Event::Viewport { width, height, rem }]);
        }
    }
    pub fn rem_size(&self) -> gpui::Pixels {
        gpui::px(self.rem.unwrap_or(crate::design::ROOT as f32))
    }
    pub fn simulate_rem_size(&mut self, rem: f32) {
        self.rem = Some(rem);
        if self.driver.is_some() {
            let (width, height) = self.viewport();
            self.run(vec![Event::Viewport { width, height, rem }]);
        }
    }
    /// The reader's UTC offset is `minutes` now: the dates the view writes
    /// read in that zone from the next frame on.
    pub fn simulate_offset(&mut self, minutes: i32) {
        self.run(vec![Event::Offset { minutes }]);
    }
    /// The host lost the tree and asks for it whole.
    pub fn simulate_resync(&mut self) {
        self.run(vec![Event::Resync]);
    }
    pub fn wants_animation_frame(&self) -> bool {
        self.frame.animation_frame.is_some()
    }
    /// The host's input clock: what each simulated key, modifier change and
    /// animation frame is stamped with (`Window::event_at`). It starts at
    /// zero and moves only when the test moves it.
    pub fn input_clock(&self) -> std::time::Duration {
        self.input_clock
    }
    /// Sets the input clock to `at`; the host's clock never goes back, and
    /// neither does this one.
    pub fn set_input_clock(&mut self, at: std::time::Duration) {
        assert!(
            at >= self.input_clock,
            "the input clock goes back from {:?} to {at:?}",
            self.input_clock
        );
        self.input_clock = at;
    }
    pub fn advance_input_clock(&mut self, by: std::time::Duration) {
        self.input_clock += by;
    }
    pub fn simulate_animation_frame(&mut self, elapsed: std::time::Duration) {
        let requests_through = self.frame.animation_frame.expect(
            "the host draws an animation frame only for a view whose last frame asked for one",
        );
        self.run(vec![Event::AnimationFrame {
            elapsed_micros: micros(elapsed),
            requests_through,
            at_micros: micros(self.input_clock),
        }]);
    }

    /// A pane `rows` rows tall: every list in the tree is asked for the
    /// rows it would show, as the host asks after it lays the frame out.
    /// A list anchored at its end shows its last rows, a uniform list
    /// scrolled to a row shows that row; every other list its first rows.
    /// Before this (or [`simulate_range`](Self::simulate_range)) a list
    /// holds the window it sized from its viewport, as the first frame on
    /// the host does; rows the window holds change nothing.
    pub fn simulate_viewport(&mut self, rows: usize) {
        let mut events = Vec::new();
        let row = crate::design::size::ROW.to_pixels(self.rem_size());
        super::chain(self.root(), &mut |chain| {
            let node = chain.last().unwrap();
            if let Some(range) = shown(node, rows) {
                events.extend(range_events(node, range, row));
            }
            false
        });
        assert!(!events.is_empty(), "no list in {:?}", self.keys());
        self.run(events);
    }
    /// The list at or inside `key` scrolled to show `range`.
    pub fn simulate_range(&mut self, key: &str, range: std::ops::Range<usize>) {
        let mut events = None;
        let row = crate::design::size::ROW.to_pixels(self.rem_size());
        super::chain(self.node(key), &mut |chain| {
            let node = chain.last().unwrap();
            if matches!(node, Node::UniformList { .. } | Node::List { .. }) {
                events = Some(range_events(node, range.clone(), row));
            }
            events.is_some()
        });
        let Some(events) = events else {
            panic!("no list at or inside {key:?}");
        };
        self.run(events);
    }
}

fn micros(time: std::time::Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

fn keystroke_of(keystroke: &str) -> gpui::Keystroke {
    gpui::Keystroke::parse_with_os(keystroke, gpui::OperatingSystem::Unknown)
        .expect("a keystroke gpui reads")
}

fn route(chain: &[&Node], key: &str, what: &str, pick: fn(&Interactivity) -> Option<u32>) -> u32 {
    chain
        .last()
        .and_then(|node| node.interactivity())
        .and_then(pick)
        .unwrap_or_else(|| panic!("{key:?} has no {what} route"))
}

fn along(
    chain: &[&Node],
    from: usize,
    capture: fn(&Interactivity) -> Option<u32>,
    bubble: fn(&Interactivity) -> Option<u32>,
    event: impl Fn(u32, DispatchPhase) -> Event,
) -> Vec<Event> {
    let routes = |nodes: &[&Node], pick: fn(&Interactivity) -> Option<u32>| {
        nodes
            .iter()
            .filter_map(move |node| node.interactivity().and_then(pick))
            .collect::<Vec<_>>()
    };
    let captured = routes(chain, capture)
        .into_iter()
        .map(|handler| event(handler, DispatchPhase::Capture));
    let bubbled = routes(&chain[from..], bubble)
        .into_iter()
        .rev()
        .map(|handler| event(handler, DispatchPhase::Bubble));
    captured.chain(bubbled).collect()
}

fn press_of(root: &Node, hears: &[&Node], under: &[&Node]) -> (Option<Focus>, Vec<Event>) {
    let mut events = downs(root, hears, under, &gpui::MouseDownEvent::default());
    let up = gpui::MouseUpEvent::default();
    events.extend(ups(root, hears, up_stops_at(hears), &up));
    let click = clicked_by_hand(1, gpui::Modifiers::default());
    events.extend(clicks(hears, &click, None));
    (focus::pressed(hears), events)
}

fn downs(
    root: &Node,
    chain: &[&Node],
    under: &[&Node],
    event: &gpui::MouseDownEvent,
) -> Vec<Event> {
    let on_a_handle = chain
        .iter()
        .any(|node| matches!(node, Node::ResizeHandle { .. }));
    let is_lost = on_a_handle & (event.button != gpui::MouseButton::Left);
    let hears: &[&Node] = match is_lost {
        true => &[],
        false => &chain[press_stops_at(chain)..],
    };
    let event = wire::interactivity::MouseDown::from(event);
    let mut events = along(
        hears,
        0,
        |i| i.capture_mouse_down,
        |i| i.on_mouse_down,
        |handler, phase| Event::MouseDown {
            handler,
            phase,
            event,
        },
    );
    let outside = outside(root, under, |i| i.on_mouse_down_out);
    events.extend(outside.map(|handler| Event::MouseDownOut { handler, event }));
    events
}

fn ups(root: &Node, chain: &[&Node], from: usize, event: &gpui::MouseUpEvent) -> Vec<Event> {
    let event = wire::interactivity::MouseUp::from(event);
    let mut events = along(
        chain,
        from,
        |i| i.capture_mouse_up,
        |i| i.on_mouse_up,
        |handler, phase| Event::MouseUp {
            handler,
            phase,
            event,
        },
    );
    let outside = outside(root, chain, |i| i.on_mouse_up_out);
    events.extend(outside.map(|handler| Event::MouseUpOut { handler, event }));
    events
}

fn is_a_click_by_a_hold(event: &Event) -> bool {
    let Event::Click { event, .. } = event else {
        return false;
    };
    let wire::click::Click::Touch { long_press, .. } = event else {
        return false;
    };
    *long_press
}

fn clicked_by_hand(click_count: usize, modifiers: gpui::Modifiers) -> gpui::ClickEvent {
    gpui::ClickEvent::Mouse(gpui::MouseClickEvent {
        down: gpui::MouseDownEvent {
            modifiers,
            click_count,
            ..Default::default()
        },
        up: gpui::MouseUpEvent {
            modifiers,
            click_count,
            ..Default::default()
        },
    })
}

/// The press on `chain` the host takes with the secondary key held: the deepest node the click reaches that
/// hears one and says its address, and that address.
fn opens_by_itself(
    chain: &[&Node],
    click: &gpui::ClickEvent,
    command_keys: bool,
) -> Option<(usize, String)> {
    let held = click.modifiers();
    let is_held = match command_keys {
        true => held.platform,
        false => held.control,
    };
    let reached = (click_stops_at(chain)..chain.len()).rev();
    reached.filter(|_| is_held).find_map(|at| {
        let own = chain[at].interactivity()?;
        let link = own.on_click.and(own.resource.as_ref())?;
        Some((at, link.to_string()))
    })
}

/// The click at each node that hears it, from the deepest out to the one inside `taken_at`.
fn clicks(chain: &[&Node], click: &gpui::ClickEvent, taken_at: Option<usize>) -> Vec<Event> {
    let goes_out_to = match click.is_keyboard() {
        true => chain.len() - 1,
        false => click_stops_at(chain),
    };
    let reaches_from = taken_at.map_or(goes_out_to, |at| at + 1);
    along(
        chain,
        reaches_from,
        |_| None,
        |i| i.on_click,
        |handler, _| Event::Click {
            handler,
            event: click.into(),
        },
    )
}

fn consumed_at(
    chain: &[&Node],
    keystroke: &gpui::Keystroke,
    key_os: gpui::OperatingSystem,
) -> Option<(usize, Option<Event>)> {
    let plain = !keystroke.modifiers.modified();
    for (at, node) in chain.iter().enumerate().rev() {
        if let Node::Overlay {
            on_dismiss: Some(message),
            ..
        }
        | Node::Sheet {
            on_dismiss: Some(message),
            ..
        } = node
            && plain
            && keystroke.key == "escape"
            && focus::modal_layer(&chain[at..])
        {
            return Some((at + 1, Some(Event::Message(*message))));
        }
        let Some(interactivity) = node.interactivity() else {
            continue;
        };
        let holds_the_keyboard = at + 1 == chain.len();
        let own_keys = match holds_the_keyboard {
            true => interactivity.consumes_own_keys.as_slice(),
            false => &[],
        };
        let is_typed = matches!(chain.last(), Some(Node::Field { .. }));
        let at_rest = match is_typed {
            true => &[],
            false => interactivity.consumes_keys_at_rest.as_slice(),
        };
        let consumes = interactivity
            .consumes_keys
            .iter()
            .chain(own_keys)
            .chain(at_rest)
            .any(|consumed| {
                gpui::Keystroke::parse_with_os(consumed, key_os).is_ok_and(|consumed| {
                    consumed.key == keystroke.key && consumed.modifiers == keystroke.modifiers
                })
            });
        if consumes {
            return Some((at, None));
        }
    }
    None
}

fn click_stops_at(chain: &[&Node]) -> usize {
    stops_at(chain, |i| i.consumes_click || blocks(i))
}

fn up_stops_at(chain: &[&Node]) -> usize {
    let at = click_stops_at(chain);
    let consumed = chain[at].interactivity().is_some_and(|i| i.consumes_click);
    at + usize::from(consumed)
}

fn press_stops_at(chain: &[&Node]) -> usize {
    stops_at(chain, blocks)
}

fn blocks(i: &Interactivity) -> bool {
    i.occlude || i.block_mouse_except_scroll
}

fn stops_at(chain: &[&Node], stops: fn(&Interactivity) -> bool) -> usize {
    for (at, node) in chain.iter().enumerate().rev() {
        if let Node::Overlay { children, .. } = node
            && chain.get(at + 1).is_some_and(|inside| {
                children
                    .get(1)
                    .is_some_and(|layer| std::ptr::eq(layer, *inside))
            })
        {
            return at + 1;
        }
        if let Node::Sheet { child, .. } = node
            && chain
                .get(at + 1)
                .is_some_and(|inside| std::ptr::eq(&**child, *inside))
        {
            return at + 1;
        }
        if node.interactivity().is_some_and(stops) {
            return at;
        }
    }
    0
}

fn outside<'a>(
    root: &'a Node,
    chain: &[&Node],
    pick: fn(&Interactivity) -> Option<u32>,
) -> impl Iterator<Item = u32> + 'a {
    let on: Vec<*const Node> = chain.iter().map(|node| *node as *const Node).collect();
    let mut out = Vec::new();
    super::chain(root, &mut |nodes| {
        let node = *nodes.last().unwrap();
        if !on.contains(&(node as *const Node))
            && let Some(handler) = node.interactivity().and_then(pick)
        {
            out.push(handler);
        }
        false
    });
    out.into_iter()
}

fn shown(node: &Node, rows: usize) -> Option<std::ops::Range<usize>> {
    use wire::list::{ListAlignment, UniformListScrollStrategy as Strategy};
    let (count, rows, start) = match node {
        Node::UniformList {
            count,
            scroll_request,
            ..
        } => {
            let start = scroll_request.map_or(0, |request| match request.strategy {
                Strategy::Top => request.index,
                Strategy::Center => request.index.saturating_sub(rows / 2),
                Strategy::Bottom => (request.index + 1).saturating_sub(rows),
                Strategy::Nearest if request.index < rows => 0,
                Strategy::Nearest => request.index + 1 - rows,
            });
            (*count, rows, start)
        }
        Node::List {
            item_count,
            alignment,
            following_tail,
            ..
        } => {
            let tail = *alignment == ListAlignment::Bottom || *following_tail;
            (*item_count, rows, if tail { usize::MAX } else { 0 })
        }
        _ => return None,
    };
    let start = start.min(count.saturating_sub(rows));
    Some(start..(start + rows).min(count))
}

fn range_events(node: &Node, range: std::ops::Range<usize>, row: gpui::Pixels) -> Vec<Event> {
    match node {
        Node::UniformList {
            path, route, count, ..
        } => vec![
            Event::UniformListRange {
                path: path.clone(),
                route: *route,
                start: range.start as u32,
                end: range.end as u32,
                item_height: f32::from(row),
            },
            Event::UniformListState {
                path: path.clone(),
                route: *route,
                top_index: range.start as u32,
                scrollable: range.len() < *count,
                scrolled_to_end: Some(range.end >= *count),
            },
        ],
        Node::List {
            item_count,
            following_tail,
            request_handler,
            scroll_handler,
            ..
        } => {
            let mut events = vec![Event::ListRequest {
                handler: *request_handler,
                request: wire::ListRequest {
                    start: range.start,
                    end: range.end,
                },
            }];
            events.extend(scroll_handler.map(|handler| Event::ListScroll {
                handler,
                event: wire::ListScroll {
                    visible_start: range.start,
                    visible_end: range.end,
                    count: *item_count,
                    is_scrolled: false,
                    is_following_tail: *following_tail,
                    offset: wire::ListOffset {
                        item_ix: range.start,
                        offset_in_item: 0.,
                    },
                },
            }));
            events
        }
        _ => unreachable!("a list"),
    }
}

mod undo;

#[cfg(test)]
mod tests;
