//! What the shelf's lanes draw: the rows of its list, which are a phone's whole screen and narrow ones
//! beside the gallery, and the gallery's cards, each with its canvas's first screen.
use super::covers::Shows;
use super::folders::Line;
use super::lanes::{Lane, Lanes, Part};
use super::*;
use crate::drawing::Beneath;
use crate::paper::{put_at, shown_at};

const LEAST: f32 = 200.;
const GAP: f32 = 16.;

const MOST: f32 = 6.;

const WIDER: f32 = 4. / 3.;

const AROUND: f32 = 26.;

const STEP: f32 = 8.;

const INDENT: f32 = 16.;

const MONTH: u64 = 30 * 86_400_000;

const NAME_LINES: usize = 2;

/// How many cards stand beside each other, and how wide each is, in the body's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Across {
    pub columns: usize,
    card: f32,
}

impl Across {
    pub fn of(width: f32) -> Across {
        let room = width - 2. * design::spacing::BLOCK as f32 + GAP;
        let columns = (room / (LEAST + GAP)).floor().clamp(1., MOST);
        let card = room / columns - GAP;
        Across {
            columns: columns as usize,
            card: (card / STEP).floor() * STEP,
        }
    }

    fn laid(self) -> Div {
        let lane = div().flex().gap(design::rem(GAP.into()));
        lane.px(space::BLOCK).pt(space::BLOCK)
    }

    fn fits(self, [width, height]: [f32; 2]) -> f32 {
        let across = (self.card - AROUND) / width;
        let down = (self.card / WIDER - AROUND) / height;
        across.min(down).min(1.)
    }
}

/// What all lines are drawn with.
#[derive(Clone)]
pub struct Look {
    pub ladder: design::Ladder,
    pub theme: Theme,
    pub items: design::Items,
}

/// What a line says: its name, and under or beside that where it lies and when it changed.
struct Told {
    name: String,
    folder: Option<String>,
    end: String,
    said: String,
}

/// When a canvas changed: as short as the end of a line has room for, and in words for who hears it.
fn when(changed: u64, now: u64) -> (String, String) {
    match now.saturating_sub(changed) {
        ..MONTH => (
            design::ago(now, changed),
            design::ago_in_words(now, changed),
        ),
        _ => (design::day(changed), design::day(changed)),
    }
}

/// A canvas's name on two lines at most, all of it in a narrow window.
fn name_lines(name: String, ladder: &design::Ladder) -> Div {
    let words = div().min_w_0().whitespace_normal();
    let words = words.when(!ladder.narrow, |words| words.line_clamp(NAME_LINES));
    words.child(name)
}

/// A folder's path. Where its line has no room, what leads to the folder is cut and the folder it ends
/// in stays whole.
fn path_words(path: &str, ladder: &design::Ladder) -> Div {
    if ladder.narrow {
        return design::one_line(div(), ladder).child(path.to_owned());
    }
    let (leads, ends) = path.split_at(path.rfind('/').unwrap_or_default());
    let leads = (!leads.is_empty()).then(|| div().min_w_0().truncate().child(leads.to_owned()));
    let last = div().flex_none().max_w_full().truncate();
    div()
        .flex()
        .min_w_0()
        .children(leads)
        .child(last.child(ends.to_owned()))
}

impl Told {
    fn of(line: &Line, cx: &Context<Canvas>) -> Told {
        match line {
            Line::Folder { name, count, .. } => {
                let holds = match count {
                    1 => say!(n1_canvas).to_owned(),
                    count => say!(count_canvases, count),
                };
                Told {
                    name: name.clone(),
                    folder: None,
                    end: design::grouped(*count as u64),
                    said: design::heard([name.clone(), holds]),
                }
            }
            Line::Canvas { canvas, folder } => {
                let changed = canvas.changed;
                let told = changed.and_then(|changed| cx.timed(move |now| when(changed, now)));
                let (end, heard) = told.unwrap_or_default();
                let name = canvas.name().to_owned();
                let said = [name.clone(), folder.clone().unwrap_or_default(), heard];
                Told {
                    name,
                    folder: folder.clone(),
                    end,
                    said: design::heard(said),
                }
            }
        }
    }
}

fn id_of(line: &Line) -> ElementId {
    let path = line.path();
    let id = match line.is_a_folder() {
        true => format!("canvas/in:{path}"),
        false => format!("canvas/at:{path}"),
    };
    ElementId::Name(id.into())
}

fn glyph_of(line: &Line) -> &'static str {
    match line {
        Line::Folder { path, .. } if path.is_empty() => "layout-grid",
        Line::Folder { .. } => "folder",
        Line::Canvas { .. } => "pen-tool",
    }
}

impl Look {
    fn head(&self, part: Part) -> AnyElement {
        let (id, name) = match part {
            Part::Recent => ("canvas/recent", say!(recent)),
            Part::Folders => ("canvas/folders", say!(folders)),
            Part::Whole => return div().into_any_element(),
        };
        design::section_head(id, name, &self.ladder, &self.theme).into_any_element()
    }

    fn row(&self, line: &Line, told: Told) -> Stateful<Div> {
        let Look { ladder, theme, .. } = self;
        let glyph = design::icon(glyph_of(line), ladder.icon_row).text_color(theme.muted);
        let title = match line.is_a_folder() {
            true => path_words(&told.name, ladder),
            false => name_lines(told.name, ladder),
        };
        let title = title.text_type(ladder.body).text_color(theme.foreground);
        let folder = told.folder.map(|folder| {
            let words = path_words(&folder, ladder);
            words.text_type(ladder.secondary).text_color(theme.muted)
        });
        let is_tall = folder.is_some();
        let end = design::row_caption(told.end, ladder, theme).flex_none();
        let row = design::row(id_of(line), ladder, theme)
            .child(design::lead(glyph))
            .child(design::row_words(title).children(folder))
            .child(end.figures())
            .aria_selected(false)
            .when(is_tall, |row| row.min_h(ladder.row_tall));
        design::pressed(row, ladder)
    }

    fn narrow(&self, line: &Line, told: Told, is_chosen: bool) -> Stateful<Div> {
        let Look { ladder, theme, .. } = self;
        let (deep, count) = match line {
            Line::Folder { deep, .. } => (*deep, Some(told.end)),
            Line::Canvas { .. } => (0, None),
        };
        let count = count.map(|count| {
            let count = design::row_caption(count, ladder, theme);
            count.flex_none().figures()
        });
        let glyph = design::icon(glyph_of(line), ladder.icon_row).text_color(theme.muted);
        let name = match line.is_a_folder() {
            true => path_words(&told.name, ladder)
                .text_type(ladder.body)
                .text_color(theme.foreground),
            false => design::row_title(told.name, ladder, theme).truncate(),
        };
        let hovered = theme.surface;
        div()
            .id(id_of(line))
            .w_full()
            .min_h(ladder.control)
            .flex()
            .items_center()
            .gap(space::SM)
            .pl(space::BLOCK + design::rem((INDENT * deep as f32).into()))
            .pr(space::BLOCK)
            .hover(move |style| style.bg(hovered))
            .when(is_chosen, |row| row.bg(theme.surface_raised))
            .aria_selected(is_chosen)
            .child(glyph.flex_none())
            .child(name.flex_1().min_w_0())
            .children(count)
    }

    fn card(
        &self,
        line: &Line,
        told: Told,
        shown: Option<AnyElement>,
        is_lit: bool,
    ) -> Stateful<Div> {
        let Look { ladder, theme, .. } = self;
        let edge = match is_lit {
            true => theme.foreground,
            false => theme.border,
        };
        let mut picture = div()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .bg(theme.surface)
            .border_1()
            .border_color(edge)
            .children(shown);
        picture.style().aspect_ratio = Some(WIDER);
        let hovered = theme.border_strong;
        let name = name_lines(told.name, ladder)
            .text_type(ladder.body)
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.foreground);
        let folder = told.folder.map(|folder| path_words(&folder, ladder));
        let end = match (&folder, told.end.is_empty()) {
            (_, true) => None,
            (Some(_), false) => Some(format!("· {}", told.end)),
            (None, false) => Some(told.end),
        };
        let under = div()
            .flex()
            .gap(space::XXS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .children(folder)
            .children(end.map(|end| div().flex_none().child(end)));
        let words = div()
            .pt(space::XS)
            .flex()
            .flex_col()
            .child(name)
            .child(design::wraps(under, ladder));
        div()
            .id(ElementId::Name(
                format!("canvas/card:{}", line.path()).into(),
            ))
            .group("canvas-card")
            .aria_selected(false)
            .flex()
            .flex_col()
            .child(picture.when(!is_lit, |picture| {
                picture.group_hover("canvas-card", move |style| style.border_color(hovered))
            }))
            .child(words)
    }
}

fn shrunk(path: &str, screen: &Drawing, across: Across, zoom: f32) -> Option<AnyElement> {
    let size = screen.area()?.size;
    let scale = across.fits(size) * zoom;
    if scale <= 0. {
        return None;
    }
    let [width, height] = size.map(|side| px(side * scale));
    let alone = Beneath::default();
    let shown = put_at([0., 0.], shown_at(path, screen, scale, None, None, alone));
    let shown = div().relative().flex_none().w(width).h(height).child(shown);
    Some(shown.into_any_element())
}

impl Canvas {
    fn lines(
        &self,
        lanes: &Lanes,
        at: Range<usize>,
        look: &Look,
        cx: &Context<Self>,
        draws: impl Fn(&Line, Told, bool) -> Stateful<Div>,
    ) -> Vec<Stateful<Div>> {
        let drawn = at.filter_map(|place| {
            let line = lanes.line(place)?;
            let told = Told::of(line, cx);
            let said = told.said.clone();
            let drawn = draws(line, told, lanes.is_lit(place)).aria_label(said);
            Some(look.items.item(place, drawn, Role::ListBoxOption))
        });
        drawn.collect()
    }

    pub fn listed(&self, at: usize, look: &Look, cx: &Context<Self>) -> AnyElement {
        let lanes = &self.shelf.list;
        let lines = match lanes.lane(at) {
            Some(Lane::Lines(lines)) => lines.clone(),
            Some(Lane::Head(part)) => return look.head(*part),
            None => return div().into_any_element(),
        };
        let chosen = self.shelf.chosen();
        let drawn = self.lines(lanes, lines, look, cx, |line, told, is_lit| {
            let line = match look.ladder.touch {
                true => look.row(line, told),
                false => look.narrow(line, told, Some(line.path()) == chosen),
            };
            line.when(is_lit, |line| line.bg(look.theme.surface))
        });
        div()
            .id(("canvas/line", at))
            .w_full()
            .children(drawn)
            .into_any_element()
    }

    pub fn lane(&self, at: usize, across: Across, look: &Look, cx: &Context<Self>) -> AnyElement {
        let lanes = &self.shelf.gallery;
        let Some(Lane::Lines(lines)) = lanes.lane(at) else {
            return div().into_any_element();
        };
        let zoom = f32::from(cx.rem_size()) / design::ROOT as f32;
        let drawn = self.lines(lanes, lines.clone(), look, cx, |line, told, is_lit| {
            let shown = match line.canvas().map(|canvas| self.shelf.covers.of(canvas)) {
                Some(Shows::Coming) => None,
                Some(Shows::Screen(screen)) => shrunk(line.path(), screen, across, zoom),
                Some(Shows::Nothing) | None => {
                    let glyph = design::icon(glyph_of(line), look.ladder.icon);
                    Some(glyph.text_color(look.theme.faint).into_any_element())
                }
            };
            look.card(line, told, shown, is_lit)
        });
        let is_last = at + 1 == lanes.drawn.item_count();
        let missing = across.columns.saturating_sub(drawn.len());
        let cells = drawn.into_iter().map(|line| line.flex_1().min_w_0());
        across
            .laid()
            .id(("canvas/lane", at))
            .when(is_last, |lane| lane.pb(space::BLOCK))
            .children(cells)
            .children((0..missing).map(|_| div().flex_1().min_w_0()))
            .into_any_element()
    }
}

pub fn names_to_come(ladder: &design::Ladder, theme: &Theme) -> Div {
    const NAMES: [f32; 7] = [0.5, 0.6, 0.45, 0.7, 0.55, 0.4, 0.6];
    let name = |wide: f32| {
        let line =
            design::placeholder::line(ladder.body, view::relative(wide), theme.surface_raised);
        let row = div().min_h(ladder.control).px(space::BLOCK);
        row.flex().items_center().child(line)
    };
    div().flex().flex_col().children(NAMES.map(name))
}

pub fn cards_to_come(across: Across, ladder: &design::Ladder, theme: &Theme) -> Div {
    let card = || {
        let mut picture = design::placeholder::bar(theme.surface_raised).w_full();
        picture.style().aspect_ratio = Some(WIDER);
        let name = view::relative(0.6);
        let name = design::placeholder::line(ladder.body, name, theme.surface_raised);
        let card = div().flex_1().min_w_0().flex().flex_col();
        card.child(picture).child(name.pt(space::XS))
    };
    let lane = || across.laid().children((0..across.columns).map(|_| card()));
    div().flex().flex_col().children([lane(), lane(), lane()])
}
