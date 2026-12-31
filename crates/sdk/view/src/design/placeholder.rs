//! Shapes where a read has not landed, under a progress line for a whole pane. [`coming`] draws
//! the kit's own rows, facts and heads; a view whose rows are its own draws theirs from [`line`],
//! [`face`] and [`bar`] in a [`pane`] or a smaller [`region`].
use super::{Face, Ladder, Type, rem, space};
use crate::prelude::*;
use crate::{Div, Hsla, Length, Pixels, Rems, Stateful, px, relative};

// gpui-kit's list loading row (`crates/component/src/list/loading.rs`): a title's bar 192 wide
// over a caption's 256 wide, each no wider than its slot, and three such rows.
pub const TITLE: Pixels = px(192.);
pub const CAPTION: Pixels = px(256.);
pub const ROWS: usize = 3;
pub const PAGE: usize = 14;

const TITLES: [f32; 5] = [0.9, 0.62, 0.78, 0.5, 0.7];
const CAPTIONS: [f32; 5] = [0.86, 1., 0.68, 0.92, 0.76];
const SAID: [f32; 4] = [1., 0.94, 0.98, 0.56];
const NAMED: Pixels = px(72.);
const READ_W: Rems = rem(560.);

// A box where something not read yet goes, `fill` the raised tone of the ground it sits on
// (`theme.surface_raised`, gpui-kit's `skeleton.background`; `theme.sidebar_raised` on a
// sidebar). The caller sizes it.
pub fn bar(fill: Hsla) -> Div {
    div().flex_none().bg(fill)
}

// A line of `role` words not read yet: a bar as tall as the role's letters, `width` wide and no
// wider than its slot, centred on the line the words take.
pub fn line(role: Type, width: impl Into<Length>, fill: Hsla) -> Div {
    let width: Length = width.into();
    let leading = (role.line_h() - role.size) / 2.;
    div()
        .w_full()
        .py(leading)
        .child(bar(fill).h(role.size).w(width).max_w_full())
}

// A face not read yet: `face`'s round box.
pub fn face(face: impl Into<Face>, fill: Hsla) -> Div {
    bar(fill).size(face.into().side).rounded_full()
}

// What holds a read's placeholders: one group that says it is busy, named `label`, so a screen
// reader hears what is being read where the eye sees `shapes`. They pulse in a node of their own: a
// host plays no `enter` on one that repeats.
pub fn region(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shapes: Div,
) -> Stateful<Div> {
    stands(id)
        .role(Role::Group)
        .aria_label(label)
        .child(pulsing(shapes))
}

pub fn pane(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shapes: Div,
    theme: &Theme,
) -> Stateful<Div> {
    let label = label.into();
    let line = super::quiet(label.clone(), theme)
        .flex_none()
        .px(space::BLOCK)
        .py(space::SM);
    stands(id)
        .role(Role::ProgressIndicator)
        .aria_label(label)
        .aria_live(crate::accesskit::Live::Polite)
        .flex()
        .flex_col()
        .w_full()
        .min_h_0()
        .overflow_hidden()
        .child(line)
        .child(pulsing(shapes).flex_auto().min_h_0().overflow_hidden())
}

fn stands(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .aria_busy(true)
        .motion(super::shows_if_it_lasts())
}

fn pulsing(shapes: Div) -> Stateful<Div> {
    shapes.id("shapes").motion(super::pulses())
}

/// What a row or a page's head leads with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    Nothing,
    Icon,
    Face,
}

enum Part {
    Head(Lead),
    Rows {
        lead: Lead,
        is_captioned: bool,
        many: usize,
    },
    Said(usize),
    Facts(usize),
}

/// A page, or a part of one, that is still being read: see [`coming`].
pub struct Coming<'a> {
    id: ElementId,
    label: SharedString,
    parts: Vec<Part>,
    side: Rems,
    look: (&'a Ladder, &'a Theme),
}

pub fn coming<'a>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    ladder: &'a Ladder,
    theme: &'a Theme,
) -> Coming<'a> {
    Coming {
        id: id.into(),
        label: label.into(),
        parts: Vec::new(),
        side: space::BLOCK,
        look: (ladder, theme),
    }
}

impl Coming<'_> {
    pub fn inset(mut self) -> Self {
        self.side = Rems(0.);
        self
    }

    pub fn head(self, lead: Lead) -> Self {
        self.and(Part::Head(lead))
    }

    pub fn rows(self, lead: Lead, many: usize) -> Self {
        self.and(Part::Rows {
            lead,
            is_captioned: true,
            many,
        })
    }

    pub fn names(self, lead: Lead, many: usize) -> Self {
        self.and(Part::Rows {
            lead,
            is_captioned: false,
            many,
        })
    }

    pub fn said(self, many: usize) -> Self {
        self.and(Part::Said(many))
    }

    pub fn facts(self, many: usize) -> Self {
        self.and(Part::Facts(many))
    }

    fn and(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }

    fn shapes(&self) -> Div {
        let drawn: Vec<Div> = self.parts.iter().map(|part| self.drawn(part)).collect();
        div().flex().flex_col().children(drawn)
    }

    pub fn pane(self) -> Stateful<Div> {
        let shapes = self.shapes();
        pane(self.id, self.label, shapes, self.look.1)
    }

    pub fn build(self) -> Stateful<Div> {
        let shapes = self.shapes();
        super::announced(stands(self.id))
            .aria_value(self.label)
            .child(pulsing(shapes))
            .w_full()
            .min_h(px(0.))
            .overflow_hidden()
    }

    fn drawn(&self, part: &Part) -> Div {
        match *part {
            Part::Head(lead) => self.titled(lead),
            Part::Rows {
                lead,
                is_captioned,
                many,
            } => {
                let row = |at| self.row(lead, is_captioned, at).opacity(faint(at, many));
                div().children((0..many).map(row))
            }
            Part::Said(many) => {
                let fill = self.look.1.surface_raised;
                let line = |at: usize| {
                    let width = relative(SAID[at % SAID.len()]);
                    line(self.look.0.body, width, fill).opacity(faint(at, many))
                };
                let lines = div().px(self.side).py(space::MD);
                lines.max_w(READ_W).children((0..many).map(line))
            }
            Part::Facts(many) => {
                let facts = div().px(self.side).py(space::SM);
                facts.children((0..many).map(|at| self.fact(at)))
            }
        }
    }

    fn titled(&self, lead: Lead) -> Div {
        let (ladder, theme) = self.look;
        let fill = theme.surface_raised;
        let mark = match lead {
            Lead::Nothing => None,
            Lead::Icon => Some(bar(fill).size(ladder.avatar_detail.side)),
            Lead::Face => Some(face(ladder.avatar_detail, fill)),
        };
        let words = super::row_words(line(ladder.title, title_at(0), fill));
        let words = words.child(line(ladder.secondary, caption_at(2), fill));
        let head = div().flex().items_center().gap(space::LG);
        let head = head.px(self.side).py(space::LG);
        head.children(mark).child(words)
    }

    fn row(&self, lead: Lead, is_captioned: bool, at: usize) -> Div {
        let (ladder, theme) = self.look;
        let fill = theme.surface_raised;
        let mark = match lead {
            Lead::Nothing => None,
            Lead::Icon => Some(super::lead(bar(fill).size(ladder.icon_row))),
            Lead::Face => Some(face(ladder.avatar, fill)),
        };
        let title = line(ladder.body, title_at(at), fill);
        let words = super::row_words(title);
        let caption = is_captioned.then(|| line(ladder.secondary, caption_at(at), fill));
        let words = words.children(caption);
        super::row_box(ladder)
            .px(self.side)
            .border_color(theme.border)
            .when(is_captioned, |row| row.min_h(ladder.row_tall))
            .children(mark)
            .child(words)
    }

    fn fact(&self, at: usize) -> Div {
        let (ladder, theme) = self.look;
        let fill = theme.surface_raised;
        let share = TITLES[at % TITLES.len()];
        let label = line(ladder.secondary, NAMED * share, fill);
        let value = line(ladder.secondary, TITLE * share, fill);
        super::paired(label, value, ladder)
    }
}

pub fn faint(at: usize, many: usize) -> f32 {
    1. - at as f32 / many as f32
}

pub fn title_at(at: usize) -> Pixels {
    TITLE * TITLES[at % TITLES.len()]
}

pub fn caption_at(at: usize) -> Pixels {
    CAPTION * CAPTIONS[at % CAPTIONS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{POINTER, TOUCH, row, row_caption, row_title, row_words};
    use crate::wire;

    fn lower(element: impl IntoElement) -> (wire::Node, wire::Styles) {
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| element);
        (node, styles)
    }

    fn holds_words(node: &wire::Node) -> bool {
        matches!(node, wire::Node::Text(_)) || node.children().iter().any(holds_words)
    }

    #[test]
    fn a_region_of_placeholders_says_it_is_busy_and_draws_no_words() {
        let theme = Theme::light();
        let fill = theme.surface_raised;
        let rows = (0..ROWS).map(|_| {
            div()
                .flex()
                .child(face(TOUCH.avatar, fill))
                .child(line(TOUCH.body, TITLE, fill))
        });
        let shapes = div().children(rows);
        let (node, styles) = lower(region("loading", "Reading messages", shapes));
        let held = node.interactivity().expect("a group");
        assert_eq!(held.role, Some(Role::Group));
        assert_eq!(held.aria.label.as_deref(), Some("Reading messages"));
        assert!(held.aria.busy);
        let enter = held
            .motion
            .as_ref()
            .and_then(|motion| motion.enter.as_ref());
        let enter = enter.expect("a read over in a moment shows no shapes");
        assert_eq!(enter.timing.delay_ms, crate::design::READ_UNSEEN_MS);
        let from = enter.pose.style.expect("a pose to come from");
        assert_eq!(styles[from].opacity, Some(0.));
        let shapes = &node.children()[0];
        let pulse = shapes
            .interactivity()
            .and_then(|held| held.motion.as_ref())
            .and_then(|motion| motion.repeat.as_ref());
        assert!(
            pulse.is_some_and(|leg| leg.alternate),
            "the shapes pulse while they stand"
        );
        assert_eq!(shapes.children().len(), ROWS);
        assert!(!holds_words(&node), "{node:?}");
        assert!(wire::audit(&node).is_empty());
    }

    #[test]
    fn a_line_to_come_is_as_tall_as_the_words_that_replace_it() {
        let theme = Theme::light();
        for ladder in [&TOUCH, &POINTER] {
            let (node, styles) = lower(line(ladder.body, TITLE, theme.surface_raised));
            let leading = (ladder.body.line_h() - ladder.body.size) / 2.;
            assert!(leading.0 > 0., "letters are lower than their line");
            let slot = &styles[node.style().expect("a styled line")];
            assert_eq!(slot.padding.top, Some(leading.into()));
            assert_eq!(slot.padding.bottom, Some(leading.into()));
            let drawn = &styles[node.children()[0].style().expect("a styled bar")];
            assert_eq!(drawn.size.height, Some(ladder.body.size.into()));
            assert_eq!(drawn.size.width, Some(TITLE.into()));
            assert_eq!(drawn.background, Some(theme.surface_raised.into()));
        }
    }

    #[test]
    fn a_face_is_its_sides_round_box() {
        let theme = Theme::light();
        let (node, styles) = lower(face(TOUCH.avatar, theme.surface_raised));
        let drawn = &styles[node.style().expect("a styled face")];
        let side = Some(TOUCH.avatar.side.into());
        assert_eq!((drawn.size.width, drawn.size.height), (side, side));
        assert!(node.children().is_empty());
    }

    #[test]
    fn what_is_coming_draws_no_words_and_says_what_it_is() {
        let theme = Theme::light();
        for ladder in [&TOUCH, &POINTER] {
            let page = coming("task-reading", "Reading the task", ladder, &theme);
            let page = page.head(Lead::Face).facts(ROWS).said(4);
            let page = page.names(Lead::Icon, 2).rows(Lead::Face, PAGE);
            let (node, _) = lower(page.build());
            let held = node.interactivity().expect("a status");
            assert_eq!(held.aria.value.as_deref(), Some("Reading the task"));
            assert!(held.aria.busy & held.aria.live.is_some());
            assert!(!holds_words(&node), "{node:?}");
            assert!(wire::audit(&node).is_empty());
            let parts = node.children()[0].children();
            let many: Vec<usize> = parts.iter().map(|part| part.children().len()).collect();
            assert_eq!(many, [2, ROWS, 4, 2, PAGE]);
        }
    }

    #[test]
    fn a_pane_shows_its_progress_label_above_the_shapes_and_only_the_shapes_pulse() {
        let theme = Theme::light();
        for ladder in [&TOUCH, &POINTER] {
            let read = coming("reading", "Reading the list", ladder, &theme);
            let (node, _) = lower(read.names(Lead::Icon, PAGE).pane());
            let held = node.interactivity().unwrap();
            assert_eq!(held.role, Some(Role::ProgressIndicator));
            assert_eq!(held.aria.label.as_deref(), Some("Reading the list"));
            assert!(held.aria.busy & held.aria.live.is_some());
            assert!(held.motion.as_ref().unwrap().enter.is_some());
            let [line, shapes] = node.children() else {
                panic!()
            };
            assert!(holds_words(line) & !holds_words(shapes));
            let pulse = shapes.interactivity().unwrap().motion.as_ref().unwrap();
            assert!(pulse.repeat.is_some());
            assert!(wire::audit(&node).is_empty());
        }
    }

    #[test]
    fn a_row_to_come_stands_as_the_kits_row_does() {
        let theme = Theme::light();
        for ladder in [&TOUCH, &POINTER] {
            let page = coming("tasks-reading", "Reading the tasks", ladder, &theme);
            let (node, styles) = lower(page.rows(Lead::Nothing, 1).build());
            let shape = &node.children()[0].children()[0].children()[0];
            let shape = &styles[shape.style().expect("a styled row")];
            let words = row_words(row_title("Ada", ladder, &theme));
            let words = words.child(row_caption("#42", ladder, &theme));
            let real = row("ada", ladder, &theme).min_h(ladder.row_tall);
            let (real, styles) = lower(real.child(words));
            let real = &styles[real.style().expect("a styled row")];
            assert_eq!(shape.min_size.height, real.min_size.height);
            assert_eq!(shape.padding.left, real.padding.left);
            assert_eq!(shape.padding.top, real.padding.top);
            assert_eq!(shape.border_widths.bottom, real.border_widths.bottom);
            assert_eq!(shape.gap.width, real.gap.width);
        }
    }

    #[test]
    fn a_lists_rows_fade_towards_the_last() {
        let theme = Theme::light();
        let page = coming("tasks-reading", "Reading the tasks", &TOUCH, &theme);
        let (node, styles) = lower(page.rows(Lead::Nothing, ROWS).build());
        let rows = node.children()[0].children()[0].children();
        let seen = |row: &wire::Node| styles[row.style().expect("a styled row")].opacity;
        let seen: Vec<f32> = rows.iter().filter_map(seen).collect();
        assert_eq!(seen.len(), ROWS);
        assert!(seen.is_sorted_by(|above, under| above > under), "{seen:?}");
    }
}
