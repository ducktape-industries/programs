//! GPUI-shaped rich text recipes lowered into one native host paragraph.
use crate::methods::Haptic;
use crate::{
    AnyElement, App, Div, Element, ElementId, InteractiveElement, IntoElement, Lowering, Window,
    wire,
};
use gpui::{
    ClickEvent, HighlightStyle, MouseMoveEvent, SharedString, StyleRefinement, Styled, TextRun,
    TextStyle,
};
use std::ops::Range;
use std::rc::Rc;

type ClickListener = Box<dyn Fn(usize, &mut Window, &mut App)>;
type HoverListener = Box<dyn Fn(Option<usize>, MouseMoveEvent, &mut Window, &mut App)>;
type AuxClickListener = Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>;
type AuxClicks = Box<(Vec<Range<usize>>, AuxClickListener)>;

pub struct StyledText {
    text: SharedString,
    runs: Option<Vec<TextRun>>,
    highlights: Option<Vec<(Range<usize>, HighlightStyle)>>,
    extras: Option<Box<Extras>>,
    style: Box<StyleRefinement>,
}

#[derive(Default)]
struct Extras {
    font_family_overrides: Vec<(Range<usize>, SharedString)>,
    marks: Vec<wire::TextMark>,
    language: Option<String>,
    code_line: Option<wire::CodeLine>,
    drawn: Vec<(Range<usize>, AnyElement)>,
    aux_ranges: Box<[(Range<usize>, u32)]>,
}

impl StyledText {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            runs: None,
            highlights: None,
            extras: None,
            style: Box::default(),
        }
    }

    pub fn code_line(mut self, source: u32, line: u32) -> Self {
        self.extras.get_or_insert_default().code_line = Some(wire::CodeLine { source, line });
        self
    }

    pub fn with_marks(mut self, marks: impl IntoIterator<Item = wire::TextMark>) -> Self {
        self.extras.get_or_insert_default().marks = marks.into_iter().collect();
        self
    }

    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.extras.get_or_insert_default().language = Some(language.into());
        self
    }

    pub fn with_default_highlights(
        self,
        default_style: &TextStyle,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        debug_assert!(self.highlights.is_none());
        let mut runs = Vec::new();
        let mut offset = 0;
        for (range, highlight) in highlights {
            if offset < range.start {
                runs.push(default_style.clone().to_run(range.start - offset));
            }
            runs.push(
                default_style
                    .clone()
                    .highlight(highlight)
                    .to_run(range.len()),
            );
            offset = range.end;
        }
        if offset < self.text.len() {
            runs.push(default_style.to_run(self.text.len() - offset));
        }
        self.with_runs(runs)
    }

    pub fn with_highlights(
        mut self,
        highlights: impl IntoIterator<Item = (Range<usize>, HighlightStyle)>,
    ) -> Self {
        debug_assert!(self.runs.is_none());
        self.highlights = Some(highlights.into_iter().collect());
        self
    }

    pub fn with_font_family_overrides(
        mut self,
        overrides: impl IntoIterator<Item = (Range<usize>, SharedString)>,
    ) -> Self {
        self.extras.get_or_insert_default().font_family_overrides = overrides.into_iter().collect();
        self
    }

    pub fn with_runs(mut self, runs: Vec<TextRun>) -> Self {
        let mut text = &*self.text;
        for run in &runs {
            text = text.get(run.len..).unwrap_or_else(|| {
                #[cfg(debug_assertions)]
                panic!("invalid text run. Text: '{text}', run: {run:?}");
                #[cfg(not(debug_assertions))]
                panic!("invalid text run");
            });
        }
        assert!(text.is_empty(), "invalid text run");
        self.runs = Some(runs);
        self
    }

    fn lower(
        self,
        lowering: &mut Lowering<'_>,
        id: Option<wire::ElementIdWire>,
        clickable_ranges: Vec<Range<usize>>,
        on_click: Option<u32>,
        on_hover: Option<u32>,
        tooltip: Option<u32>,
    ) -> wire::Node {
        let runs = match self.runs {
            Some(runs) => wire::RichTextRuns::Runs(runs.into_iter().map(Into::into).collect()),
            None => wire::RichTextRuns::Highlights(
                self.highlights
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(range, style)| (range, style.into()))
                    .collect(),
            ),
        };
        let extras = self.extras.map(|extras| *extras).unwrap_or_default();
        let (drawn_ranges, children): (Vec<_>, Vec<_>) = (extras.drawn.into_iter())
            .map(|(range, element)| (range, lowering.lower_element(element)))
            .unzip();
        wire::Node::RichText {
            id,
            style: lowering.style(&self.style),
            text: self.text.to_string(),
            runs,
            font_family_overrides: extras.font_family_overrides,
            clickable_ranges,
            on_click,
            on_hover,
            tooltip,
            marks: extras.marks.into(),
            language: extras.language,
            code_line: extras.code_line,
            drawn_ranges: drawn_ranges.into(),
            children,
            aux_ranges: extras.aux_ranges,
        }
    }
}

impl Styled for StyledText {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl IntoElement for StyledText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for StyledText {
    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        (*self).lower(lowering, None, Vec::new(), None, None, None)
    }
}

pub struct InteractiveText {
    id: ElementId,
    text: StyledText,
    clickable_ranges: Vec<Range<usize>>,
    on_click: Option<ClickListener>,
    on_hover: Option<HoverListener>,
    tooltip: Option<crate::slots::RichTextTooltipBuilder>,
    on_aux_click: Option<AuxClicks>,
}

impl InteractiveText {
    pub fn new(id: impl Into<ElementId>, text: StyledText) -> Self {
        Self {
            id: id.into(),
            text,
            clickable_ranges: Vec::new(),
            on_click: None,
            on_hover: None,
            tooltip: None,
            on_aux_click: None,
        }
    }

    pub fn on_click(
        mut self,
        ranges: Vec<Range<usize>>,
        listener: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clickable_ranges = ranges;
        self.on_click = Some(Box::new(listener));
        self
    }

    /// Hears which of `ranges` the second button went down on, a finger was held on, or the keys ask
    /// the menu of, and keeps that press from the nodes around the text. A press beside `ranges`, and
    /// any in an app from before [`wire::AUX_RANGE_LEVEL`], is theirs as ever.
    pub fn on_aux_click(
        mut self,
        ranges: Vec<Range<usize>>,
        listener: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_aux_click = Some(Box::new((ranges, Rc::new(listener))));
        self
    }

    /// Draws `drawn` in place of the words at `range`, one line's and past the range before it. The
    /// words stay the text's: a press, a selection, a copy and a screen reader meet them as ever, and
    /// `drawn` takes no press. Only for a host whose
    /// [`Hosted::draws_text_ranges`](crate::methods::Hosted::draws_text_ranges).
    pub fn draw_over(mut self, range: Range<usize>, drawn: Div) -> Self {
        let filed_under_its_place = drawn.id(ElementId::Integer(range.start as u64));
        let extras = self.text.extras.get_or_insert_default();
        (extras.drawn).push((range, filed_under_its_place.into_any_element()));
        self
    }

    pub fn on_hover(
        mut self,
        listener: impl Fn(Option<usize>, MouseMoveEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_hover = Some(Box::new(listener));
        self
    }

    pub fn tooltip(
        mut self,
        builder: impl Fn(usize, &mut Window, &mut App) -> Option<crate::AnyView> + 'static,
    ) -> Self {
        self.tooltip = Some(Box::new(builder));
        self
    }
}

impl Styled for InteractiveText {
    fn style(&mut self) -> &mut StyleRefinement {
        self.text.style()
    }
}

impl IntoElement for InteractiveText {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for InteractiveText {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self {
            mut text,
            clickable_ranges,
            on_click,
            on_hover,
            tooltip,
            on_aux_click,
            ..
        } = *self;
        let id = lowering.current_path().last().cloned();
        let on_click = on_click.map(|listener| {
            lowering.route(
                crate::slots::Kind::RichClick,
                move |index: &u32, window, cx| {
                    let pressed = |cx: &mut App| listener(*index as usize, window, cx);
                    crate::interactivity::feel(Haptic::Touch, |_| true, cx, pressed);
                },
            )
        });
        let on_hover = on_hover.map(|listener| {
            lowering.route(
                crate::slots::Kind::RichHover,
                move |event: &wire::RichTextHover, window, cx| {
                    listener(
                        event.index.map(|index| index as usize),
                        MouseMoveEvent {
                            position: event.position,
                            pressed_button: event.pressed_button.map(Into::into),
                            modifiers: event.modifiers,
                        },
                        window,
                        cx,
                    )
                },
            )
        });
        let tooltip = tooltip.map(|builder| lowering.rich_text_tooltip(builder));
        if let Some(aux_clicks) = on_aux_click {
            let (ranges, listener) = *aux_clicks;
            let routed = |(at, range)| {
                let listener = listener.clone();
                let route = lowering.route(
                    crate::slots::Kind::AuxClick,
                    move |event: &ClickEvent, window, cx| {
                        let pressed = |cx: &mut App| listener(at, event, window, cx);
                        let opens = |app: &App| app.inner.dirty.get();
                        crate::interactivity::feel(Haptic::Catch, opens, cx, pressed);
                    },
                );
                (range, route)
            };
            text.extras.get_or_insert_default().aux_ranges =
                ranges.into_iter().enumerate().map(routed).collect();
        }
        text.lower(lowering, id, clickable_ranges, on_click, on_hover, tooltip)
    }
}

impl gpui::prelude::FluentBuilder for StyledText {}
impl gpui::prelude::FluentBuilder for InteractiveText {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ParentElement;
    use std::cell::RefCell;

    #[test]
    fn a_new_frame_replaces_the_old_rich_text_callback() {
        let hits = Rc::new(RefCell::new(Vec::new()));
        let mut app = App::for_driver();
        let first_hits = hits.clone();
        let mut window = app.window();
        let first = Lowering::new(&mut window, &mut app).lower(
            InteractiveText::new("rich", StyledText::new("one"))
                .on_click(std::iter::once(0..3).collect(), move |_, _, _| {
                    first_hits.borrow_mut().push(1)
                }),
        );
        let wire::Node::RichText {
            on_click: Some(first_handler),
            ..
        } = first
        else {
            panic!("first frame route");
        };
        let second_hits = hits.clone();
        let mut window = app.window();
        let second = Lowering::new(&mut window, &mut app).lower(
            InteractiveText::new("rich", StyledText::new("two"))
                .on_click(std::iter::once(0..3).collect(), move |_, _, _| {
                    second_hits.borrow_mut().push(2)
                }),
        );
        let wire::Node::RichText {
            on_click: Some(second_handler),
            ..
        } = second
        else {
            panic!("second frame route");
        };
        assert_eq!(first_handler, second_handler);
        let slots = app.inner.slots.clone();
        let mut window = app.window();
        assert!(crate::slots::run_route(
            &slots,
            first_handler,
            &0u32,
            &mut window,
            &mut app,
        ));
        assert_eq!(&*hits.borrow(), &[2]);
    }

    #[test]
    fn what_is_drawn_over_words_leaves_the_text_and_is_filed_under_its_place() {
        let pill = |name: &str| crate::div().child(crate::div().id("face").child(name.to_owned()));
        let mut app = App::for_driver();
        let mut window = app.window();
        let node = Lowering::new(&mut window, &mut app).lower(
            InteractiveText::new("rich", StyledText::new("@ada, @eddy"))
                .draw_over(0..4, pill("ada"))
                .draw_over(6..11, pill("eddy")),
        );
        let wire::Node::RichText {
            text,
            drawn_ranges,
            children,
            ..
        } = &node
        else {
            panic!("rich text")
        };
        assert_eq!(text, "@ada, @eddy");
        assert_eq!(drawn_ranges[..], [0..4, 6..11]);
        let filed: Vec<_> = (children.iter())
            .map(|drawn| drawn.identity().cloned())
            .collect();
        let places = [0, 6].map(|place| Some(wire::ElementIdWire::Integer(place)));
        assert_eq!(filed, places);
        assert_eq!(node.children(), &children[..]);
    }

    #[test]
    fn two_ranges_dispatch_distinct_value_indices() {
        let hits = Rc::new(RefCell::new(Vec::new()));
        let routed = hits.clone();
        let mut app = App::for_driver();
        let mut window = app.window();
        let node = Lowering::new(&mut window, &mut app).lower(
            InteractiveText::new("rich", StyledText::new("one two"))
                .on_click(vec![0..3, 4..7], move |index, _, _| {
                    routed.borrow_mut().push(index)
                }),
        );
        let wire::Node::RichText {
            on_click: Some(handler),
            ..
        } = node
        else {
            panic!("rich text route");
        };
        let slots = app.inner.slots.clone();
        for index in [0u32, 1] {
            let mut window = app.window();
            assert!(crate::slots::run_route(
                &slots,
                handler,
                &index,
                &mut window,
                &mut app,
            ));
        }
        assert_eq!(&*hits.borrow(), &[0, 1]);
    }

    #[test]
    fn each_range_that_hears_aux_clicks_has_a_route_of_its_own() {
        let hits = Rc::new(RefCell::new(Vec::new()));
        let routed = hits.clone();
        let mut app = App::for_driver();
        let mut window = app.window();
        let node = Lowering::new(&mut window, &mut app).lower(
            InteractiveText::new("rich", StyledText::new("one two"))
                .on_click(vec![0..3, 4..7], |_, _, _| panic!("no click"))
                .on_aux_click(vec![0..3, 4..7], move |index, event, _, _| {
                    let by_keys = matches!(event, ClickEvent::Keyboard(_));
                    routed.borrow_mut().push((index, by_keys))
                }),
        );
        let wire::Node::RichText { aux_ranges, .. } = node else {
            panic!("rich text")
        };
        let slots = app.inner.slots.clone();
        for (_, handler) in aux_ranges.iter().rev() {
            let mut window = app.window();
            let event = ClickEvent::Keyboard(Default::default());
            assert!(crate::slots::run_route(
                &slots,
                *handler,
                &event,
                &mut window,
                &mut app,
            ));
        }
        let heard: Vec<_> = aux_ranges.iter().map(|(range, _)| range.clone()).collect();
        assert_eq!(heard, [0..3, 4..7]);
        assert_eq!(&*hits.borrow(), &[(1, true), (0, true)]);
    }
}
