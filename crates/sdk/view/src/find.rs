//! Find in a view (Cmd/Ctrl+F), one for every view: the words asked, the spans each of a view's
//! places holds in the order the view lays them, the span landed on, and the bar that asks.
use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

use crate::design::{self, Ladder, space};
use crate::prelude::*;
use crate::wire::keyboard::{Key, Named};
use crate::wire::{self, TextRange};
use crate::{App, Div, ElementId, Modifiers, Stateful, TextField, Window};

const PREVIOUS: Words = crate::sentences::previous_match_shift_enter;
const NEXT: Words = crate::sentences::next_match_enter;
const CLOSE: Words = crate::sentences::close_find_esc;

pub fn spans(text: &str, terms: &[String]) -> Vec<Range<usize>> {
    let as_typed = ::words::found_ranges(text, &[terms.join(" ")]);
    if !as_typed.is_empty() {
        return as_typed;
    }
    let folded = ::words::fold(text);
    let holds_every = !terms.is_empty() & terms.iter().all(|term| folded.contains(term.as_str()));
    match holds_every {
        true => ::words::found_ranges(text, terms),
        false => Vec::new(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step<P> {
    Landed(P),
    Further,
    Stayed,
}

type Hits = BTreeMap<usize, Vec<Range<usize>>>;

/// What a view's places showed of its find at one time, shared with the find until it moves.
#[derive(Debug)]
pub struct Found<P> {
    places: Rc<Vec<P>>,
    hits: Rc<Hits>,
    current: Option<(usize, usize)>,
}

impl<P> Default for Found<P> {
    fn default() -> Self {
        Self {
            places: Rc::default(),
            hits: Rc::default(),
            current: None,
        }
    }
}

impl<P: Clone + Eq + Hash> Found<P> {
    /// Each place that shows other spans than it did, or lands on another of them.
    pub fn moved_since(&self, was: &Self) -> Vec<P> {
        let is_as_it_was = Rc::ptr_eq(&self.places, &was.places)
            & Rc::ptr_eq(&self.hits, &was.hits)
            & (self.current == was.current);
        if is_as_it_was {
            return Vec::new();
        }
        let (was, now) = (was.shown(), self.shown());
        let come = now.keys().filter(|place| !was.contains_key(*place));
        let places = was.keys().chain(come);
        let moved = places.filter(|place| was.get(*place) != now.get(*place));
        moved.map(|place| P::clone(place)).collect()
    }

    fn shown(&self) -> HashMap<&P, (&[Range<usize>], Option<usize>)> {
        let shown = self.hits.iter().filter_map(|(at, spans)| {
            let landed = self.current.filter(|(current, _)| current == at);
            let place = self.places.get(*at)?;
            Some((place, (spans.as_slice(), landed.map(|(_, span)| span))))
        });
        shown.collect()
    }
}

/// A view's find: its field, the words asked, each laid place's spans in the view's order, the
/// span landed on, and whether the view holds more past its last place.
pub struct Find<P> {
    pub draft: TextField,
    terms: Vec<String>,
    places: Rc<Vec<P>>,
    index: HashMap<P, usize>,
    hits: Rc<Hits>,
    total: usize,
    current: Option<(usize, usize)>,
    before: usize,
    more: bool,
}

impl<P> Default for Find<P> {
    fn default() -> Self {
        Self {
            draft: TextField::default(),
            terms: Vec::new(),
            places: Rc::default(),
            index: HashMap::new(),
            hits: Rc::default(),
            total: 0,
            current: None,
            before: 0,
            more: false,
        }
    }
}

impl<P: Clone + Eq + Hash> Find<P> {
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    pub fn count(&self) -> usize {
        self.total
    }

    pub fn retyped(&mut self) -> bool {
        let terms = ::words::search_terms(&self.draft.text());
        let moved = terms != self.terms;
        if moved {
            *self = Self {
                draft: std::mem::take(&mut self.draft),
                terms,
                ..Self::default()
            };
        }
        moved
    }

    pub fn spans(&self, text: &str) -> Vec<Range<usize>> {
        spans(text, &self.terms)
    }

    pub fn lay(&mut self, places: impl IntoIterator<Item = (P, Vec<Range<usize>>)>) {
        let landed =
            (self.current).and_then(|(at, span)| Some((self.places.get(at)?.clone(), span)));
        let (mut laid, mut hits) = (Vec::new(), Hits::new());
        self.index.clear();
        self.total = 0;
        for (place, spans) in places {
            if self.index.contains_key(&place) {
                continue;
            }
            let at = laid.len();
            self.index.insert(place.clone(), at);
            laid.push(place);
            self.total += spans.len();
            if !spans.is_empty() {
                hits.insert(at, spans);
            }
        }
        self.places = Rc::new(laid);
        self.hits = Rc::new(hits);
        self.current = landed.and_then(|(place, span)| {
            let at = *self.index.get(&place)?;
            (span < self.held(at)).then_some((at, span))
        });
        self.before = match self.current {
            Some((at, _)) => self.hits.range(..at).map(|(_, spans)| spans.len()).sum(),
            None => 0,
        };
    }

    pub fn knows(&self, place: &P) -> bool {
        self.index.contains_key(place)
    }

    pub fn seen(&mut self, place: &P, spans: Vec<Range<usize>>) {
        let Some(&at) = self.index.get(place) else {
            return;
        };
        let (was, now) = (self.held(at), spans.len());
        let is_as_it_was = self.hits.get(&at).map_or(&[][..], Vec::as_slice) == spans.as_slice();
        if !is_as_it_was {
            let hits = Rc::make_mut(&mut self.hits);
            match spans.is_empty() {
                true => hits.remove(&at),
                false => hits.insert(at, spans),
            };
        }
        self.total = self.total + now - was;
        match self.current {
            Some((current, _)) if at < current => self.before = self.before + now - was,
            Some((current, span)) if (at == current) & (span >= now) => self.current = None,
            _ => {}
        }
    }

    pub fn set_more(&mut self, more: bool) {
        self.more = more;
    }

    pub fn step(&mut self, forward: bool) -> Step<P> {
        let next = match (self.current, forward) {
            (Some((at, span)), true) => self.after(at, span),
            (Some((at, span)), false) => self.prior(at, span),
            (None, _) => None,
        };
        let next = match (next, forward, self.more) {
            (Some(next), _, _) => next,
            (None, true, true) if self.current.is_some() | self.hits.is_empty() => {
                return Step::Further;
            }
            (None, false, true) => return Step::Stayed,
            (None, true, _) => match self.first() {
                Some(first) => first,
                None => return Step::Stayed,
            },
            (None, false, false) => match self.last() {
                Some(last) => last,
                None => return Step::Stayed,
            },
        };
        self.before = match self.current {
            Some((at, _)) if next.0 == at => self.before,
            Some((at, _)) if forward & (next.0 > at) => self.before + self.held(at),
            Some((at, _)) if !forward & (next.0 < at) => self.before - self.held(next.0),
            _ if forward => 0,
            _ => self.total - self.held(next.0),
        };
        self.current = Some(next);
        Step::Landed(self.places[next.0].clone())
    }

    fn leads(&self, forward: bool) -> bool {
        let looks_further = forward & self.more & !self.terms.is_empty();
        (self.total > 0) | looks_further
    }

    pub fn landed(&self) -> Option<(&P, Range<usize>)> {
        let (at, span) = self.current?;
        Some((&self.places[at], self.hits.get(&at)?.get(span)?.clone()))
    }

    pub fn holds(&self, place: &P) -> bool {
        (self.index.get(place)).is_some_and(|at| self.hits.contains_key(at))
    }

    pub fn said(&self) -> Option<String> {
        if self.terms.is_empty() {
            return None;
        }
        let more = match self.more {
            true => "+",
            false => "",
        };
        Some(match (self.current, self.total) {
            (Some((_, span)), total) => {
                let at = self.before + span + 1;
                say!(at_of_total_more, at, total, more)
            }
            (None, 0) if self.more => say!(none_loaded_enter_searches_further).to_owned(),
            (None, 0) => say!(no_matches).to_owned(),
            (None, 1) => say!(n1_match_more, more),
            (None, total) => say!(total_matches_more, total, more),
        })
    }

    pub fn shown(&self) -> Found<P> {
        Found {
            places: Rc::clone(&self.places),
            hits: Rc::clone(&self.hits),
            current: self.current,
        }
    }

    pub fn found(&self, place: &P) -> Vec<(TextRange, bool)> {
        let Some(&at) = self.index.get(place) else {
            return Vec::new();
        };
        let current = (self.current).and_then(|(landed, span)| (landed == at).then_some(span));
        (self.hits.get(&at).into_iter().flatten().enumerate())
            .map(|(span, range)| {
                let range = TextRange {
                    start: range.start as u32,
                    end: range.end as u32,
                };
                (range, current == Some(span))
            })
            .collect()
    }

    fn held(&self, at: usize) -> usize {
        self.hits.get(&at).map_or(0, Vec::len)
    }

    fn after(&self, at: usize, span: usize) -> Option<(usize, usize)> {
        match span + 1 < self.held(at) {
            true => Some((at, span + 1)),
            false => self.hits.range(at + 1..).next().map(|(&next, _)| (next, 0)),
        }
    }

    fn prior(&self, at: usize, span: usize) -> Option<(usize, usize)> {
        match span {
            0 => {
                (self.hits.range(..at).next_back()).map(|(&prior, spans)| (prior, spans.len() - 1))
            }
            _ => Some((at, span - 1)),
        }
    }

    fn first(&self) -> Option<(usize, usize)> {
        self.hits.keys().next().map(|&first| (first, 0))
    }

    fn last(&self) -> Option<(usize, usize)> {
        (self.hits.iter().next_back()).map(|(&last, spans)| (last, spans.len() - 1))
    }
}

type OnStep = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type OnClose = Rc<dyn Fn(&(), &mut Window, &mut App)>;
type OnChange = Box<dyn Fn(&wire::TextChange, &mut Window, &mut App)>;

/// The find bar: its field, where it stands among the matches, and the buttons Enter, Shift+Enter
/// and Escape stand for, the one Enter stands for drawn up where a view's next match lies above. A
/// step that would lead nowhere has its button off.
pub struct Bar {
    id: String,
    field: TextField,
    label: String,
    said: Option<String>,
    searching: bool,
    forward_up: bool,
    leads_back: bool,
    leads_on: bool,
    changed: Option<OnChange>,
    step: Option<OnStep>,
    close: Option<OnClose>,
}

impl Bar {
    pub fn new<P: Clone + Eq + Hash>(
        id: impl Into<String>,
        find: &Find<P>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            field: find.draft.clone(),
            label: label.into(),
            said: None,
            searching: false,
            forward_up: false,
            leads_back: find.leads(false),
            leads_on: find.leads(true),
            changed: None,
            step: None,
            close: None,
        }
    }

    pub fn said(mut self, said: Option<String>) -> Self {
        self.said = said;
        self
    }

    pub fn searching(mut self, searching: bool) -> Self {
        self.searching = searching;
        self
    }

    pub fn forward_up(mut self) -> Self {
        self.forward_up = true;
        self
    }

    pub fn on_change(
        mut self,
        listener: impl Fn(&wire::TextChange, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.changed = Some(Box::new(listener));
        self
    }

    pub fn on_step(mut self, listener: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.step = Some(Rc::new(listener));
        self
    }

    pub fn on_close(mut self, listener: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        self.close = Some(Rc::new(listener));
        self
    }

    pub fn draw(self, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
        let Bar {
            id,
            field,
            label,
            said,
            searching,
            forward_up,
            leads_back,
            leads_on,
            changed,
            step,
            close,
        } = self;
        let (keyed_step, keyed_close) = (step.clone(), close.clone());
        let keys = move |event: &KeyDownEvent, window: &mut Window, app: &mut App| {
            let forward = !event.keystroke.modifiers.shift;
            match (event.keystroke.key.as_str(), &keyed_step, &keyed_close) {
                ("enter", Some(step), _) => step(&forward, window, app),
                ("escape", _, Some(close)) => close(&(), window, app),
                _ => {}
            }
        };
        let claim = |key, shift| wire::KeyClaim {
            key: Key::Named(key),
            modifiers: Modifiers {
                shift,
                ..Modifiers::default()
            },
            command: false,
        };
        let named = |name: &str| ElementId::Name(format!("{id}-{name}").into());
        let input = Input::new(ElementId::Name(id.clone().into()), &field, label.clone())
            .placeholder(label.clone())
            .caret_only()
            .claims([
                claim(Named::Enter, false),
                claim(Named::Enter, true),
                claim(Named::Escape, false),
            ])
            .on_key(keys)
            .flex_1()
            .min_w_0()
            .h_full()
            .border_color(Hsla::transparent_black())
            .px(space::LG)
            .text_type(ladder.body)
            .text_color(theme.foreground);
        let input = match changed {
            Some(changed) => input.on_change(changed),
            None => input,
        };
        let said = said.map(|said| {
            let said = match searching {
                true => design::reading(named("said"), said, theme),
                false => div()
                    .id(named("said"))
                    .text_size(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .role(Role::Status)
                    .aria_live(crate::accesskit::Live::Polite)
                    .child(said),
            };
            said.flex_none().pr(space::LG).flex().items_center()
        });
        let asked = div()
            .id(named("box"))
            .h(ladder.control)
            .flex()
            .border_1()
            .border_color(theme.faint)
            .bg(theme.background)
            .child(input)
            .children(said);
        let asked = design::beside(design::field_focus_within(asked, theme, |lit| lit));
        let stepping = |forward: bool| {
            let step = step.clone();
            move |_: &ClickEvent, window: &mut Window, app: &mut App| {
                if let Some(step) = &step {
                    step(&forward, window, app);
                }
            }
        };
        let closing = move |_: &ClickEvent, window: &mut Window, app: &mut App| {
            if let Some(close) = &close {
                close(&(), window, app);
            }
        };
        let button = |forward: bool| {
            let (name, label, leads) = match forward {
                true => ("next", NEXT, leads_on),
                false => ("previous", PREVIOUS, leads_back),
            };
            let icon = match forward == forward_up {
                true => "chevron-up",
                false => "chevron-down",
            };
            design::icon_button(
                named(name),
                design::icon(icon, ladder.icon),
                label,
                ladder,
                theme,
                stepping(forward),
            )
            .enabled(leads)
        };
        let bar = div()
            .id(named("bar"))
            .flex()
            .flex_none()
            .items_center()
            .gap(space::SM)
            .px(space::BLOCK)
            .py(space::SM)
            .border_b_1()
            .border_color(theme.border)
            .role(Role::Group)
            .aria_label(label);
        design::wraps(bar, ladder)
            .child(asked)
            .child(button(forward_up))
            .child(button(!forward_up))
            .child(design::icon_button(
                named("close"),
                design::icon("x", ladder.icon),
                CLOSE,
                ladder,
                theme,
                closing,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(words: &str) -> Find<u8> {
        let mut find = Find {
            draft: TextField::new(words),
            ..Find::default()
        };
        assert!(find.retyped());
        find
    }

    fn laid(find: &mut Find<u8>, texts: &[(u8, &str)]) {
        let places: Vec<_> = (texts.iter())
            .map(|(place, text)| (*place, find.spans(text)))
            .collect();
        find.lay(places);
    }

    #[test]
    fn the_editor_fills_the_find_box_without_drawing_a_second_edge() {
        let find = Find::<u8>::default();
        for (ladder, width) in [(design::TOUCH, 390.), (design::POINTER, 900.)] {
            for theme in [Theme::light(), Theme::dark()] {
                for bar in [
                    Bar::new("find", &find, "Find in page"),
                    Bar::new("find", &find, "Find in channel").forward_up(),
                ] {
                    let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
                        div().w_full().child(bar.draw(&ladder, &theme))
                    });
                    let style = |key: &str| {
                        let chain = crate::testing::chain_to(&node, key).unwrap();
                        &styles[chain.last().unwrap().style().unwrap()]
                    };
                    let edge = style("find-box");
                    assert_eq!(edge.size.height, Some(ladder.control.into()));
                    assert_eq!(edge.border_widths.bottom, Some(px(1.).into()));
                    let input = style("find");
                    assert_eq!(input.size.height, Some(gpui::relative(1.).into()));
                    assert_eq!(input.border_color, Some(Hsla::transparent_black()));
                    let laid = crate::testing::laid::laid(&node, &styles, width);
                    let frame = laid.place("find-box").unwrap();
                    let field = laid.place("find").unwrap();
                    assert_eq!(field.top, frame.top + 1.);
                    assert_eq!(field.bottom, frame.bottom - 1.);
                }
            }
        }
    }

    #[test]
    fn the_count_stands_in_the_field_and_moves_nothing_beside_it() {
        let find = typed("cat");
        let theme = Theme::light();
        for (ladder, width) in [(design::POINTER, 900.), (design::TOUCH, 390.)] {
            let stands = |said: Option<&str>, searching: bool| {
                let (node, styles, _) = crate::testing::lower(|_: &mut crate::Context<()>| {
                    let bar = Bar::new("find", &find, "Find")
                        .said(said.map(str::to_owned))
                        .searching(searching)
                        .draw(&ladder, &theme);
                    div().w_full().child(bar)
                });
                let laid = crate::testing::laid::laid(&node, &styles, width);
                let row = ["find-box", "find-previous", "find-next", "find-close"];
                let row = row.map(|key| laid.place(key).expect("it is drawn"));
                (row, laid.place("find-said"))
            };
            let (alone, count) = stands(None, false);
            assert_eq!(count, None);
            for (said, searching) in [("Searching", true), ("1 of 3", false), ("9 of 1204", false)]
            {
                let (row, count) = stands(Some(said), searching);
                assert_eq!(row, alone, "{said} in {width}");
                let (field, count) = (row[0], count.expect("it is said"));
                let is_in = (field.left < count.left) & (count.right <= field.right);
                assert!(is_in, "{said} at {count:?} in {field:?}");
            }
        }
    }

    #[test]
    fn a_text_is_found_only_where_it_holds_every_word_and_words_apart_are_each_marked() {
        let terms = |words: &str| ::words::search_terms(words);
        assert_eq!(spans("the Cat sat", &terms("sat CAT")), [4..7, 8..11]);
        assert!(spans("the cat", &terms("cat dog")).is_empty());
        assert!(spans("the cat", &[]).is_empty());
    }

    #[test]
    fn words_a_text_holds_as_they_were_typed_are_one_hit_wherever_they_stand_so() {
        let mut find = typed("the harbor is quiet tonight");
        laid(
            &mut find,
            &[
                (1, "The harbor is quiet tonight"),
                (2, "Is the harbor open, and is the harbor quiet?"),
            ],
        );
        assert_eq!(find.said().as_deref(), Some("1 match"));
        assert_eq!(find.step(true), Step::Landed(1));
        assert_eq!(find.said().as_deref(), Some("1 of 1"));
        assert_eq!(find.landed(), Some((&1, 0..27)));
        let terms = ::words::search_terms("the harbor");
        assert_eq!(
            spans("Is the harbor open, and is the harbor quiet?", &terms),
            [3..13, 27..37]
        );
    }

    #[test]
    fn enter_steps_round_the_hits_in_the_order_laid_and_shift_enter_steps_back() {
        let mut find = typed("cat");
        laid(
            &mut find,
            &[(1, "a cat"), (3, "no dog"), (2, "cat and cat")],
        );
        assert_eq!(find.said().as_deref(), Some("3 matches"));
        assert_eq!(find.step(true), Step::Landed(1));
        assert_eq!(find.said().as_deref(), Some("1 of 3"));
        assert_eq!(find.found(&1), [(TextRange { start: 2, end: 5 }, true)]);
        assert_eq!(
            find.found(&2),
            [
                (TextRange { start: 0, end: 3 }, false),
                (TextRange { start: 8, end: 11 }, false),
            ]
        );
        assert!(find.found(&3).is_empty());
        assert_eq!(find.step(true), Step::Landed(2));
        assert_eq!(find.step(true), Step::Landed(2));
        assert_eq!(find.landed(), Some((&2, 8..11)));
        assert_eq!(find.said().as_deref(), Some("3 of 3"));
        assert_eq!(
            find.step(true),
            Step::Landed(1),
            "past the last it goes round"
        );
        assert_eq!(find.said().as_deref(), Some("1 of 3"));
        assert_eq!(find.step(false), Step::Landed(2), "and back the other way");
        assert_eq!(find.said().as_deref(), Some("3 of 3"));
        assert_eq!(find.step(false), Step::Landed(2));
        assert_eq!(find.said().as_deref(), Some("2 of 3"));
    }

    #[test]
    fn one_place_seen_again_moves_the_count_and_where_it_stands() {
        let mut find = typed("cat");
        laid(&mut find, &[(1, "a cat"), (2, "cat and cat")]);
        find.step(true);
        find.step(true);
        assert_eq!(find.said().as_deref(), Some("2 of 3"));
        find.seen(&1, find.spans("cat, cat"));
        assert_eq!(find.said().as_deref(), Some("3 of 4"), "a place above it");
        find.seen(&2, find.spans("cat"));
        assert_eq!(find.said().as_deref(), Some("3 of 3"));
        find.seen(&2, find.spans("dog"));
        assert_eq!(find.landed(), None, "the span landed on is gone");
        assert_eq!(find.said().as_deref(), Some("2 matches"));
        find.seen(&9, find.spans("cat"));
        assert_eq!(find.count(), 2, "a place never laid is the view's to lay");
    }

    #[test]
    fn a_lay_keeps_the_span_landed_on_where_its_place_still_is() {
        let mut find = typed("cat");
        laid(&mut find, &[(1, "a cat"), (2, "cat")]);
        find.step(true);
        find.step(true);
        laid(&mut find, &[(4, "cat cat"), (2, "cat"), (1, "a cat")]);
        assert_eq!(find.landed(), Some((&2, 0..3)));
        assert_eq!(find.said().as_deref(), Some("3 of 4"));
        laid(&mut find, &[(1, "a cat")]);
        assert_eq!(find.landed(), None);
    }

    #[test]
    fn past_the_last_place_a_view_holding_more_is_asked_for_it() {
        let mut find = typed("cat");
        find.set_more(true);
        laid(&mut find, &[(1, "dog")]);
        assert_eq!(
            find.said().as_deref(),
            Some("None loaded · Enter searches further")
        );
        assert_eq!(find.step(false), Step::Stayed);
        assert_eq!(find.step(true), Step::Further);
        assert_eq!([find.leads(false), find.leads(true)], [false, true]);
        laid(&mut find, &[(1, "dog"), (2, "a cat")]);
        assert_eq!(find.step(true), Step::Landed(2));
        assert_eq!(find.said().as_deref(), Some("1 of 1+"));
        assert_eq!(find.step(true), Step::Further);
        assert_eq!(
            find.step(false),
            Step::Stayed,
            "no going round while more lies past"
        );
        find.set_more(false);
        assert_eq!(find.step(true), Step::Landed(2));
        assert_eq!(find.said().as_deref(), Some("1 of 1"));
    }

    #[test]
    fn new_words_drop_every_place_and_words_nothing_holds_say_so() {
        let mut find = typed("cat");
        laid(&mut find, &[(1, "a cat")]);
        find.step(true);
        assert!(!find.retyped(), "the same words move nothing");
        assert!(find.landed().is_some());
        find.draft = TextField::new("zebra");
        assert!(find.retyped());
        assert!(find.landed().is_none());
        assert!(!find.knows(&1));
        laid(&mut find, &[(1, "a cat")]);
        assert_eq!(find.step(true), Step::Stayed);
        assert_eq!(find.said().as_deref(), Some("No matches"));
        assert_eq!([find.leads(false), find.leads(true)], [false, false]);
        find.draft = TextField::new("  ");
        assert!(find.retyped());
        find.set_more(true);
        assert_eq!(find.said(), None, "no words, nothing to say");
        assert_eq!([find.leads(false), find.leads(true)], [false, false]);
    }

    #[test]
    fn a_place_moved_where_it_shows_other_spans_or_the_find_lands_on_or_leaves_it() {
        let mut find = typed("cat");
        let moved = |find: &Find<u8>, was: &Found<u8>| {
            let mut moved = find.shown().moved_since(was);
            moved.sort();
            moved
        };
        let texts = [(1, "a cat"), (3, "no dog"), (2, "cat and cat")];
        laid(&mut find, &texts);
        let was = find.shown();
        assert!(moved(&find, &was).is_empty());
        assert_eq!(moved(&find, &Found::default()), [1, 2]);
        find.step(true);
        assert_eq!(moved(&find, &was), [1]);
        let was = find.shown();
        find.step(true);
        assert_eq!(moved(&find, &was), [1, 2]);
        let was = find.shown();
        laid(&mut find, &texts);
        assert!(moved(&find, &was).is_empty(), "laid again as it was");
        find.seen(&3, find.spans("a cat now"));
        assert_eq!(moved(&find, &was), [3]);
    }
}
