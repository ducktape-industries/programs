//! Event routes and sent pictures belong to one running driver.
use std::any::Any;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use gpui::Image;

use crate::wire::ElementIdWire;

type TooltipHandler =
    Rc<dyn Fn(Option<usize>, &mut crate::Window, &mut crate::App) -> Option<crate::AnyView>>;

struct TooltipRoute(TooltipHandler);
pub(crate) type TooltipBuilder =
    Box<dyn Fn(&mut crate::Window, &mut crate::App) -> crate::AnyView + 'static>;
pub(crate) type RichTextTooltipBuilder =
    Box<dyn Fn(usize, &mut crate::Window, &mut crate::App) -> Option<crate::AnyView> + 'static>;
type EventHandler<A> = Rc<dyn Fn(&A, &mut crate::Window, &mut crate::App)>;

struct EventRoute<A>(EventHandler<A>);

#[derive(Default)]
struct Tables {
    host: crate::Host,
    routes: Routes,
    tooltip_responses: Vec<crate::wire::TooltipResponse>,
    pictures: HashSet<u64>,
    images: HashMap<usize, (Weak<Image>, u64)>,
    widgets: Vec<crate::wire::WidgetCommand>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    Click,
    AuxClick,
    MouseDown,
    CaptureMouseDown,
    MouseDownOut,
    MouseUp,
    CaptureMouseUp,
    MouseUpOut,
    MousePressure,
    CaptureMousePressure,
    MouseMove,
    MouseExit,
    PressCancel,
    ScrollWheel,
    Pinch,
    CapturePinch,
    KeyDown,
    CaptureKeyDown,
    KeyUp,
    CaptureKeyUp,
    ModifiersChanged,
    Hover,
    FocusWithin,
    FileDropExit,
    FileDrop,
    Tooltip,
    Action(gpui::accesskit::Action),
    Change,
    Key,
    Submit,
    Bounds,
    WebState,
    WebSocket,
    MediaState,
    Level,
    Drag,
    Release,
    Dismiss,
    Back,
    ListRequest,
    ListScroll,
    RichClick,
    RichHover,
    RichTooltip,
    FrameAsk,
    FrameStopped,
    /// no event: what a drawn element holds
    Drawn,
    /// no event: what an element keeps for itself from one lowering to the next
    Kept,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    within: Option<u32>,
    scope: u32,
    kind: Kind,
    ordinal: u32,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ScopeKey {
    within: Option<u32>,
    parent: u32,
    segment: ElementIdWire,
}

const ROOT: u32 = 0;

enum Open {
    Unasked(ElementIdWire),
    Numbered(u32),
}

/// A listener's place, and the lowering that took it last: it goes when that lowering is let go of.
struct Slot {
    id: u32,
    taken_by: u64,
}

/// A scope with a number, and how many routes and scopes lie in it: it goes with the last of them.
struct Numbered {
    key: ScopeKey,
    holds: usize,
}

#[derive(Default)]
struct Routes {
    ids: HashMap<Key, Slot>,
    live: HashMap<u32, Rc<dyn Any>>,
    next: u32,
    within: Option<u32>,
    scopes: HashMap<ScopeKey, u32>,
    numbered: HashMap<u32, Numbered>,
    last_scope: u32,
    open: Vec<Open>,
    counters: Vec<(Kind, u32)>,
    marks: Vec<usize>,
    journals: Vec<Journal>,
    last_journal: u64,
    standing: HashSet<u64>,
    // what the content of a tooltip took, by the route that opens it, whose end is theirs
    inside: HashMap<u32, Vec<Key>>,
}

/// The routes one lowering took: they answer until it is let go of, and one that a later lowering
/// took since is that one's.
#[derive(Default)]
pub(crate) struct Journal {
    pub id: u64,
    keys: Vec<Key>,
}

impl Routes {
    fn scope(&mut self) -> u32 {
        let numbered = self
            .open
            .iter()
            .rposition(|scope| matches!(scope, Open::Numbered(_)));
        let mut parent = match numbered.map(|at| &self.open[at]) {
            Some(Open::Numbered(number)) => *number,
            _ => ROOT,
        };
        for at in numbered.map_or(0, |at| at + 1)..self.open.len() {
            let Open::Unasked(segment) = std::mem::replace(&mut self.open[at], Open::Numbered(0))
            else {
                unreachable!("every scope past the last numbered one is unasked")
            };
            let key = ScopeKey {
                within: self.within,
                parent,
                segment,
            };
            parent = match self.scopes.get(&key) {
                Some(number) => *number,
                None => self.number(key),
            };
            self.open[at] = Open::Numbered(parent);
        }
        parent
    }

    fn number(&mut self, key: ScopeKey) -> u32 {
        self.last_scope = (self.last_scope.checked_add(1)).expect("scope numbers exhausted");
        self.held_by_one_more(key.parent);
        self.scopes.insert(key.clone(), self.last_scope);
        let numbered = Numbered { key, holds: 0 };
        self.numbered.insert(self.last_scope, numbered);
        self.last_scope
    }

    fn held_by_one_more(&mut self, scope: u32) {
        if let Some(numbered) = self.numbered.get_mut(&scope) {
            numbered.holds += 1;
        }
    }

    fn held_by_one_less(&mut self, scope: u32) {
        let Some(numbered) = self.numbered.get_mut(&scope) else {
            return;
        };
        numbered.holds -= 1;
        if numbered.holds == 0 {
            let Numbered { key, .. } = self.numbered.remove(&scope).expect("just looked at");
            self.scopes.remove(&key);
            self.held_by_one_less(key.parent);
        }
    }

    fn take(&mut self, kind: Kind, route: Rc<dyn Any>) -> u32 {
        let id = self.slot_with_what_it_held(kind);
        self.live.insert(id, route);
        id
    }

    fn slot_with_what_it_held(&mut self, kind: Kind) -> u32 {
        let start = self.marks.last().copied().unwrap_or(0);
        let ordinal = match self.counters[start..]
            .iter_mut()
            .find(|(taken, _)| *taken == kind)
        {
            Some((_, taken)) => {
                *taken += 1;
                *taken - 1
            }
            None => {
                self.counters.push((kind, 1));
                0
            }
        };
        let key = Key {
            within: self.within,
            scope: self.scope(),
            kind,
            ordinal,
        };
        let taken_by = match (self.within, self.journals.last_mut()) {
            (None, Some(journal)) => {
                journal.keys.push(key);
                journal.id
            }
            _ => 0,
        };
        match self.ids.get_mut(&key) {
            Some(slot) => {
                slot.taken_by = taken_by;
                slot.id
            }
            None => {
                let id = self.next;
                self.next = id.checked_add(1).expect("route ids exhausted");
                self.ids.insert(key, Slot { id, taken_by });
                self.held_by_one_more(key.scope);
                if let Some(opener) = key.within {
                    self.inside.entry(opener).or_default().push(key);
                }
                id
            }
        }
    }

    fn begin_journal(&mut self) -> u64 {
        self.last_journal += 1;
        self.standing.insert(self.last_journal);
        self.journals.push(Journal {
            id: self.last_journal,
            keys: Vec::new(),
        });
        self.last_journal
    }

    fn end_journal(&mut self) -> Journal {
        self.journals.pop().expect("a journal begun")
    }

    fn let_go(&mut self, journal: &Journal) {
        self.standing.remove(&journal.id);
        for key in &journal.keys {
            let is_its_own = |slot: &Slot| slot.taken_by == journal.id;
            if self.ids.get(key).is_some_and(is_its_own) {
                self.free(key);
            }
        }
    }

    fn free(&mut self, key: &Key) {
        let Some(slot) = self.ids.remove(key) else {
            return;
        };
        self.live.remove(&slot.id);
        self.held_by_one_less(key.scope);
        for key in self.inside.remove(&slot.id).unwrap_or_default() {
            self.free(&key);
        }
    }

    fn get(&self, id: u32) -> Option<Rc<dyn Any>> {
        self.live.get(&id).cloned()
    }

    fn begin_lowering(&mut self, within: Option<u32>) {
        self.within = within;
        self.open.clear();
        self.counters.clear();
        self.marks.clear();
    }

    fn enter_scope(&mut self, segment: ElementIdWire) {
        self.open.push(Open::Unasked(segment));
        self.marks.push(self.counters.len());
    }

    fn leave_scope(&mut self) {
        self.open.pop();
        if let Some(mark) = self.marks.pop() {
            self.counters.truncate(mark);
        }
    }
}

#[derive(Clone, Default)]
pub struct Context(Rc<RefCell<Tables>>);

impl Context {
    pub(crate) fn with_host(host: crate::Host) -> Self {
        let context = Self::default();
        context.0.borrow_mut().host = host;
        context
    }
}

pub fn picture(context: &Context, bytes: impl AsRef<[u8]>) -> (u64, Option<Vec<u8>>) {
    let bytes = bytes.as_ref();
    send(context, hash(bytes), bytes)
}

/// An image's picture, keyed by its bytes' hash taken the first frame it
/// draws and kept while the image lives: a frame that draws it again
/// neither hashes nor copies its bytes. (gpui's own `Image::id` is a
/// `usize` hash, 32 bits on wasm32: too few to name a picture by.)
pub fn image(context: &Context, image: &Arc<Image>) -> (u64, Option<Vec<u8>>) {
    let at = Arc::as_ptr(image) as usize;
    let kept = context.0.borrow().images.get(&at).map(|(_, key)| *key);
    let key = kept.unwrap_or_else(|| {
        let key = hash(image.bytes());
        let images = &mut context.0.borrow_mut().images;
        images.retain(|_, (kept, _)| kept.strong_count() > 0);
        images.insert(at, (Arc::downgrade(image), key));
        key
    });
    send(context, key, image.bytes())
}

fn hash(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn send(context: &Context, key: u64, bytes: &[u8]) -> (u64, Option<Vec<u8>>) {
    let tables = &mut *context.0.borrow_mut();
    if !tables.pictures.insert(key) {
        return (key, None);
    }
    (key, Some(bytes.to_vec()))
}

pub(crate) fn clear_pictures(context: &Context) {
    context.0.borrow_mut().pictures.clear();
}

pub(crate) fn begin_lowering(context: &Context, within: Option<u32>) {
    context.0.borrow_mut().routes.begin_lowering(within);
}

pub(crate) fn enter_scope(context: &Context, segment: ElementIdWire) {
    context.0.borrow_mut().routes.enter_scope(segment);
}

pub(crate) fn leave_scope(context: &Context) {
    context.0.borrow_mut().routes.leave_scope();
}

pub(crate) fn begin_journal(context: &Context) -> u64 {
    context.0.borrow_mut().routes.begin_journal()
}

/// The lowering that runs now, 0 outside one: a number no lowering has.
pub(crate) fn journal(context: &Context) -> u64 {
    let routes = &context.0.borrow().routes;
    routes.journals.last().map_or(0, |journal| journal.id)
}

/// Whether what the lowering `journal` drew is on screen, or was until the frame drawn now.
pub(crate) fn stands(context: &Context, journal: u64) -> bool {
    context.0.borrow().routes.standing.contains(&journal)
}

pub(crate) fn end_journal(context: &Context) -> Journal {
    context.0.borrow_mut().routes.end_journal()
}

pub(crate) fn let_go(context: &Context, journal: &Journal) {
    let routes = &mut context.0.borrow_mut().routes;
    routes.let_go(journal);
}

pub(crate) fn hold(context: &Context, held: Rc<dyn Any>) {
    context.0.borrow_mut().routes.take(Kind::Drawn, held);
}

pub(crate) fn kept_while_drawn<T: 'static>(
    context: &Context,
    is_still: impl FnOnce(&T) -> bool,
    make: impl FnOnce() -> T,
) -> Rc<T> {
    let (slot, last) = {
        let routes = &mut context.0.borrow_mut().routes;
        let slot = routes.slot_with_what_it_held(Kind::Kept);
        (slot, routes.get(slot))
    };
    let last = last.and_then(|last| last.downcast::<T>().ok());
    last.filter(|last| is_still(last)).unwrap_or_else(|| {
        let made = Rc::new(make());
        let routes = &mut context.0.borrow_mut().routes;
        routes.live.insert(slot, made.clone());
        made
    })
}

pub(crate) fn tooltip(context: &Context, build: TooltipBuilder) -> u32 {
    let route: Rc<dyn Any> = Rc::new(TooltipRoute(Rc::new(move |_, window, cx| {
        Some(build(window, cx))
    })));
    context.0.borrow_mut().routes.take(Kind::Tooltip, route)
}

pub(crate) fn rich_text_tooltip(context: &Context, build: RichTextTooltipBuilder) -> u32 {
    let route: Rc<dyn Any> = Rc::new(TooltipRoute(Rc::new(move |index, window, cx| {
        index.and_then(|index| build(index, window, cx))
    })));
    context.0.borrow_mut().routes.take(Kind::RichTooltip, route)
}

pub(crate) fn build_tooltip(
    context: &Context,
    request: u32,
    character_index: Option<usize>,
    window: &mut crate::Window,
    app: &mut crate::App,
) -> Option<Option<crate::AnyView>> {
    let route = context.0.borrow().routes.get(request)?;
    let route = route.downcast_ref::<TooltipRoute>()?.0.clone();
    Some(route(character_index, window, app))
}

pub(crate) fn tooltip_response(context: &Context, response: crate::wire::TooltipResponse) {
    context.0.borrow_mut().tooltip_responses.push(response);
}

pub(crate) fn take_tooltip_responses(context: &Context) -> Vec<crate::wire::TooltipResponse> {
    std::mem::take(&mut context.0.borrow_mut().tooltip_responses)
}

pub(crate) fn route<A: 'static>(
    context: &Context,
    kind: Kind,
    listener: impl Fn(&A, &mut crate::Window, &mut crate::App) + 'static,
) -> u32 {
    let route: Rc<dyn Any> = Rc::new(EventRoute::<A>(Rc::new(listener)));
    context.0.borrow_mut().routes.take(kind, route)
}

pub(crate) fn run_route<A: 'static>(
    context: &Context,
    index: u32,
    event: &A,
    window: &mut crate::Window,
    app: &mut crate::App,
) -> bool {
    let handler = context.0.borrow().routes.get(index);
    let Some(route) =
        handler.and_then(|route| route.downcast_ref::<EventRoute<A>>().map(|r| r.0.clone()))
    else {
        return false;
    };
    route(event, window, app);
    true
}

pub(crate) fn host(context: &Context) -> crate::Host {
    context.0.borrow().host.clone()
}

pub(crate) fn widget(context: &Context, command: crate::wire::WidgetCommand) {
    context.0.borrow_mut().widgets.push(command);
}

pub(crate) fn take_widgets(context: &Context) -> Vec<crate::wire::WidgetCommand> {
    std::mem::take(&mut context.0.borrow_mut().widgets)
}

pub(crate) fn keep_widgets(context: &Context, waiting: Vec<crate::wire::WidgetCommand>) {
    context.0.borrow_mut().widgets = waiting;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_contexts_keep_their_own_routes_and_picture_history() {
        let first = Context::default();
        let first_route = route::<String>(&first, Kind::Change, |_, _, _| {});
        assert!(picture(&first, b"svg").1.is_some());
        {
            let second = Context::default();
            let route = route::<String>(&second, Kind::Change, |_, _, _| {});
            assert_eq!(
                (first_route, route),
                (0, 0),
                "each driver starts its own route table"
            );
            assert!(
                picture(&second, b"svg").1.is_some(),
                "a new host needs its own picture bytes"
            );
        }
        assert!(
            picture(&first, b"svg").1.is_none(),
            "returning to the first driver preserves its picture history"
        );
    }

    fn lowered(routes: &mut Routes, paths: &[&[&'static str]]) -> (Journal, Vec<u32>) {
        routes.begin_lowering(None);
        routes.begin_journal();
        let scopes = paths
            .iter()
            .map(|path| {
                for segment in *path {
                    routes.enter_scope(ElementIdWire::Name((*segment).into()));
                }
                let scope = routes.scope();
                routes.take(Kind::Click, Rc::new(()));
                path.iter().for_each(|_| routes.leave_scope());
                scope
            })
            .collect();
        (routes.end_journal(), scopes)
    }

    fn frame(
        routes: &mut Routes,
        last: &mut Option<Journal>,
        paths: &[&[&'static str]],
    ) -> Vec<u32> {
        let (journal, scopes) = lowered(routes, paths);
        if let Some(last) = last.replace(journal) {
            routes.let_go(&last);
        }
        scopes
    }

    #[test]
    fn a_scope_number_names_one_path_and_is_kept_across_frames() {
        let mut routes = Routes::default();
        let last = &mut None;
        let first = frame(&mut routes, last, &[&["a", "row"], &["b", "row"], &["row"]]);
        let [a_row, b_row, row] = first[..] else {
            unreachable!()
        };
        assert!(a_row != b_row && a_row != row && b_row != row, "{first:?}");
        assert!(!first.contains(&ROOT), "the root is no element's scope");

        let second = frame(&mut routes, last, &[&["row"], &["c", "row"], &["b", "row"]]);
        assert_eq!((second[0], second[2]), (row, b_row));
        assert!(!first.contains(&second[1]), "a new path is a new scope");

        let third = frame(&mut routes, last, &[&["a", "row"], &["b", "row"]]);
        assert_eq!(third[1], b_row);
        assert!(!first.contains(&third[0]) && !second.contains(&third[0]));
    }

    #[test]
    fn a_scope_without_a_listener_is_not_numbered() {
        let mut routes = Routes::default();
        routes.begin_lowering(None);
        routes.enter_scope(ElementIdWire::Name("page".into()));
        routes.enter_scope(ElementIdWire::Name("plain".into()));
        routes.leave_scope();
        routes.enter_scope(ElementIdWire::Name("button".into()));
        routes.take(Kind::Click, Rc::new(()));
        routes.leave_scope();
        routes.leave_scope();
        let mut numbered: Vec<_> = routes
            .scopes
            .keys()
            .map(|key| key.segment.name().unwrap().to_owned())
            .collect();
        numbered.sort();
        assert_eq!(numbered, ["button", "page"]);
    }

    #[test]
    fn a_route_goes_with_the_lowering_that_took_it_last() {
        let mut routes = Routes::default();
        let row: &[&'static str] = &["page", "row"];
        let (page, _) = lowered(&mut routes, &[&["page"]]);
        let (first, before) = lowered(&mut routes, &[row]);
        let id = routes.ids[&first.keys[0]].id;
        let (again, after) = lowered(&mut routes, &[row]);
        routes.let_go(&first);
        assert_eq!(before, after);
        assert_eq!(routes.ids[&again.keys[0]].id, id, "taken again, it stays");
        assert!(routes.get(id).is_some());
        routes.let_go(&again);
        assert!(routes.get(id).is_none());
        assert_eq!(routes.scopes.len(), 1, "the page is a route's scope still");
        routes.let_go(&page);
        assert!(routes.scopes.is_empty() && routes.numbered.is_empty());
    }

    #[test]
    fn clearing_picture_history_resends_content() {
        let context = Context::default();
        assert!(picture(&context, b"image").1.is_some());
        assert!(picture(&context, b"image").1.is_none());
        clear_pictures(&context);
        assert_eq!(
            picture(&context, b"image").1.as_deref(),
            Some(b"image".as_slice())
        );
    }
}
