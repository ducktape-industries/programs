//! What is put down on a canvas, in the look of the app itself: the design crate's colours, sizes and
//! heights, light or dark as the ground is, for a finger or for a pointer as the screen is, and what
//! was drawn on the one ground in the colours of the other.
use std::sync::LazyLock;

use design::type_scale::{Set as Letters, Step};
use design::{height, palette, spacing, weight, width};
use grida::cg::color::CGColor;
use grida::cg::fe::{FeShadow, FilterShadowEffect};
use grida::cg::stroke_width::StrokeWidth;
use grida::cg::types::{
    CGPoint, FontWeight, ImagePaintFit, LayoutPositioning, Paint, Paints, RectangularCornerRadius,
    ResourceRef, TextAlign, TextDecorationRec, TextLineHeight,
};
use grida::math2::box_fit::BoxFit;
use grida::node::factory::NodeFactory;
use grida::node::schema::{
    ContainerNodeRec, LayoutChildStyle, LayoutPositioningBasis, Node, TextSpanNodeRec,
};
use grida::runtime::invalidation::lens::paint_of;
use grida_editor::document::{Fragment, PropPatch};
use program::{Error, invalid};

use crate::{ButtonKind, Look, Side, lines};

const SANS: &str = "Instrument Sans";
const MONO: &str = "IBM Plex Mono";
const NO_COLOR: &str = "none";
const FOREGROUND: &str = "foreground";
const PRIMARY: &str = "primary";
const BORDER: &str = "border";

/// What of a look each kind of thing has.
const OF_A_BOX: &[&str] = &["fill", "border", "thick", "corner", "opacity", "shadow"];
const OF_A_PICTURE: &[&str] = &["border", "thick", "corner", "opacity", "shadow"];
const OF_A_SHAPE: &[&str] = &["fill", "border", "thick", "opacity"];
const OF_A_LINE: &[&str] = &["border", "thick", "opacity"];
const OF_A_GROUP: &[&str] = &["opacity"];
const OF_AN_ICON: &[&str] = &["fill", "opacity"];
const OF_A_TEXT: &[&str] = &[
    "fill",
    "size",
    "weight",
    "align",
    "mono",
    "underline",
    "line",
    "opacity",
];

fn has_only(look: &Look, own: &[&str], what: &str) -> Result<(), Error> {
    match look.says().find(|said| !own.contains(said)) {
        None => Ok(()),
        Some(said) => Err(invalid(format!(
            "{what} has no {said}: its look is of {}",
            own.join(", ")
        ))),
    }
}

/// Whether what shows of a node is a picture.
pub fn is_a_picture(node: &Node) -> bool {
    let last = node.fills().and_then(|fills| fills.last());
    matches!(last, Some(Paint::Image(_)))
}

/// Refuses a look that says more than a node of this kind has.
pub fn takes(node: &Node, look: &Look) -> Result<(), Error> {
    let (own, what) = match node {
        node if is_a_picture(node) => (OF_A_PICTURE, "a picture"),
        Node::TextSpan(_) | Node::AttributedText(_) => (OF_A_TEXT, "a text"),
        Node::Container(_) | Node::Tray(_) | Node::Rectangle(_) => {
            (OF_A_BOX, "a box with nothing in it")
        }
        Node::Line(_) => (OF_A_LINE, "a line"),
        Node::Group(_) => (OF_A_GROUP, "a group"),
        _ => (OF_A_SHAPE, "a shape"),
    };
    has_only(look, own, what)
}

/// What of a look is a box's own, and what is its words'.
pub fn parted(look: &Look) -> [Look; 2] {
    let letters = Look {
        size: look.size,
        weight: look.weight,
        align: look.align,
        mono: look.mono,
        underline: look.underline,
        line: look.line,
        ..Look::default()
    };
    let own = Look {
        fill: look.fill.clone(),
        border: look.border.clone(),
        thick: look.thick,
        corner: look.corner,
        opacity: look.opacity,
        shadow: look.shadow,
        ..Look::default()
    };
    [own, letters]
}

pub fn has_a_border(node: &Node) -> bool {
    let strokes = paint_of(node).strokes;
    strokes.is_some_and(|strokes| !strokes.is_empty())
}

/// Where things beside each other, each `apart` from the next, are put down for the row of them to be
/// in the middle of a box, from the box's corner.
pub fn in_the_middle([wide, high]: [f32; 2], sizes: &[[f32; 2]], apart: f32) -> Vec<[f32; 2]> {
    let long: f32 = sizes.iter().map(|[wide, _]| wide + apart).sum();
    let mut left = (wide - long + apart) / 2.;
    let stand = sizes.iter().map(|[wide, tall]| {
        let at = [left, (high - tall) / 2.];
        left += wide + apart;
        at
    });
    stand.collect()
}

/// What the look of a thing follows from where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub is_dark: bool,
    pub is_touched: bool,
}

/// The colours a button is drawn in: its ground, its border and its words.
struct Dress {
    fill: &'static str,
    border: &'static str,
    words: &'static str,
}

fn dress(kind: ButtonKind) -> Dress {
    let (fill, border, words) = match kind {
        ButtonKind::Outline => ("background", "border_strong", FOREGROUND),
        ButtonKind::Primary => ("primary", NO_COLOR, "primary_foreground"),
        ButtonKind::Quiet => (NO_COLOR, NO_COLOR, "muted"),
        ButtonKind::Danger => ("danger_soft", NO_COLOR, "danger"),
    };
    Dress {
        fill,
        border,
        words,
    }
}

impl Ground {
    /// A screen no wider than a phone's is pressed with a finger.
    pub fn on(is_dark: bool, screen: f32) -> Ground {
        Ground {
            is_dark,
            is_touched: f64::from(screen) < width::COMPACT_BELOW,
        }
    }

    fn body(self) -> Letters {
        match self.is_touched {
            true => Step::Body.touch(),
            false => Step::Body.pointer(),
        }
    }

    fn control(self) -> f64 {
        match self.is_touched {
            true => height::touch::CONTROL,
            false => height::CONTROL,
        }
    }

    pub fn color(self, said: &str) -> Result<Option<CGColor>, Error> {
        if said == NO_COLOR {
            return Ok(None);
        }
        if let Some(digits) = said.strip_prefix('#') {
            let color = u32::from_str_radix(digits, 16).ok();
            return match (digits.len(), color) {
                (6, Some(color)) => Ok(Some(CGColor::from_u32(color << 8 | 0xff))),
                (8, Some(color)) => Ok(Some(CGColor::from_u32(color))),
                _ => Err(invalid(format!("{said} is no colour: write it as #rrggbb"))),
            };
        }
        let named = colors(self.is_dark);
        let color = named.iter().find(|(name, _)| *name == said);
        let Some((_, color)) = color else {
            let names: Vec<&str> = named.iter().map(|(name, _)| *name).collect();
            return Err(invalid(format!(
                "no colour is called {said}: write #rrggbb, none, or one of {}",
                names.join(", ")
            )));
        };
        Ok(Some(*color))
    }

    pub fn paints(self, said: &str) -> Result<Paints, Error> {
        let color = self.color(said)?;
        let paints: Vec<Paint> = color.map(Paint::from).into_iter().collect();
        Ok(Paints::new(paints))
    }

    /// What a button's own words are set in.
    fn label(self, words: &str, kind: ButtonKind) -> TextSpanNodeRec {
        let (letters, weight) = match (self.is_touched, kind) {
            (true, ButtonKind::Quiet) => (Step::Body.touch(), weight::REGULAR),
            (true, _) => (Step::Body.touch(), weight::MEDIUM),
            (false, _) => (Step::Secondary.pointer(), weight::REGULAR),
        };
        let mut text = self.letters(words);
        text.text_style.font_size = letters.size as f32;
        text.text_style.font_weight = FontWeight(weight as u32);
        text
    }

    /// What a button keeps free on either side of its words, its border with it.
    fn sides(self) -> f32 {
        let inside = match self.is_touched {
            true => spacing::BLOCK,
            false => spacing::SM,
        };
        inside as f32 + 1.
    }

    /// The colours of a kind of button, those of its words beside them.
    pub fn dress(self, kind: ButtonKind) -> Result<(PropPatch, Paints), Error> {
        let dress = dress(kind);
        let look = Look {
            fill: Some(dress.fill.to_owned()),
            border: Some(dress.border.to_owned()),
            ..Look::default()
        };
        Ok((self.dyes(&look, false)?, self.paints(dress.words)?))
    }

    /// How large an icon is that stands beside words, or by itself.
    fn icon_size(self, is_alone: bool) -> f32 {
        let size = match (self.is_touched, is_alone) {
            (false, _) => height::ICON,
            (true, true) => height::touch::ICON,
            (true, false) => height::touch::ICON_ROW,
        };
        size as f32
    }

    pub fn button(self, ids: [String; 4], name: &str, face: Face<'_>) -> Result<Fragment, Error> {
        let Face {
            words,
            icon,
            kind,
            wide,
        } = face;
        let is_blank = words.is_empty() && icon.is_none();
        if is_blank {
            return Err(invalid(
                "words is empty: say what stands on the button, or give it an icon",
            ));
        }
        let [id, inner, square, traced] = ids;
        let (dress, letters) = self.dress(kind)?;
        let high = self.control() as f32;
        let mut children = Vec::new();
        let icon = icon
            .map(|icon| {
                let size = self.icon_size(words.is_empty());
                Ok((
                    size,
                    icon_in([square, traced], icon, icon, size, letters.clone())?,
                ))
            })
            .transpose()?;
        let mut text = self.label(words, kind);
        text.fills = letters;
        let measured = canvas_document::letters::lines(words, &text.text_style, None, None);
        let long = measured.size.max_width;
        let down = (high - measured.size.height) / 2.;
        let own = match (&icon, words.is_empty()) {
            (Some(_), true) => high,
            (Some((size, _)), false) => (size + APART + long + 2. * self.sides()).ceil(),
            (None, _) => (long + 2. * self.sides()).ceil(),
        };
        let wide = wide.unwrap_or(own);
        match icon {
            None => {
                text.text_align = TextAlign::Center;
                text.width = Some(wide);
                text.transform.set_translation(0., down);
            }
            Some((size, mut icon)) => {
                let sizes = match words.is_empty() {
                    true => vec![[size; 2]],
                    false => vec![[size; 2], [long, measured.size.height]],
                };
                let stand = in_the_middle([wide, high], &sizes, APART);
                set_down(&mut icon.node, stand.first().copied());
                children.push(icon);
                if let Some([x, y]) = stand.get(1) {
                    text.transform.set_translation(*x, *y);
                }
            }
        }
        if !words.is_empty() {
            children.push(Fragment {
                id: inner,
                name: Some(words.to_owned()),
                node: Node::TextSpan(text),
                children: Vec::new(),
            });
        }
        Ok(Fragment {
            id,
            name: Some(name.to_owned()),
            node: Node::Container(container([wide, high], dress)),
            children,
        })
    }

    pub fn icon(
        self,
        ids: [String; 2],
        name: &str,
        lucide: &str,
        size: Option<f32>,
        look: Option<&Look>,
    ) -> Result<Fragment, Error> {
        let none = Look::default();
        let look = look.unwrap_or(&none);
        let square = self.of_an_icon(look)?;
        let color = self.paints(look.fill.as_deref().unwrap_or(FOREGROUND))?;
        let size = size.unwrap_or_else(|| self.icon_size(false));
        let mut icon = icon_in(ids, name, lucide, size, color)?;
        if let Node::Container(node) = &mut icon.node {
            node.opacity = square.opacity.unwrap_or(1.);
        }
        Ok(icon)
    }

    /// What of an icon's look is its square's own, and not its lines'.
    pub fn of_an_icon(self, look: &Look) -> Result<PropPatch, Error> {
        has_only(look, OF_AN_ICON, "an icon")?;
        Ok(PropPatch {
            opacity: opacity(look),
            ..PropPatch::default()
        })
    }

    pub fn shape(
        self,
        id: String,
        name: &str,
        path: &str,
        look: Option<&Look>,
    ) -> Result<Fragment, Error> {
        let mut shape = lines::shape(path)?;
        let none = Look::default();
        let look = look.unwrap_or(&none);
        let is_bare = look.fill.is_none() && look.border.is_none();
        let line = Look {
            border: is_bare
                .then(|| FOREGROUND.to_owned())
                .or(look.border.clone()),
            ..look.clone()
        };
        let dyes = self.dyes(&line, false)?;
        shape.fills = dyes.fills.unwrap_or_default();
        shape.strokes = dyes.strokes.unwrap_or_default();
        shape.stroke_width = dyes.stroke_width.unwrap_or_default();
        shape.opacity = dyes.opacity.unwrap_or(1.);
        let shape = Node::Vector(shape);
        takes(&shape, look)?;
        Ok(Fragment {
            id,
            name: Some(name.to_owned()),
            node: shape,
            children: Vec::new(),
        })
    }

    /// A box the picture `source` names fills.
    pub fn picture(
        self,
        id: String,
        name: &str,
        source: ResourceRef,
        size: [f32; 2],
        look: Option<&Look>,
    ) -> Result<Fragment, Error> {
        let mut paint = NodeFactory::new().create_image_node().fill;
        paint.image = source;
        paint.fit = ImagePaintFit::Fit(BoxFit::Cover);
        self.framed(id, name, size, look, |frame| {
            frame.fills = Paints::new([Paint::Image(paint)]);
        })
    }

    pub fn text(
        self,
        id: String,
        name: &str,
        words: &str,
        wide: Option<f32>,
        look: Option<&Look>,
    ) -> Result<Fragment, Error> {
        let mut text = self.letters(words);
        text.width = wide;
        text.fills = self.paints(FOREGROUND)?;
        if let Some(look) = look {
            self.sets(&mut text, look)?;
        }
        Ok(Fragment {
            id,
            name: Some(name.to_owned()),
            node: Node::TextSpan(text),
            children: Vec::new(),
        })
    }

    pub fn boxed(
        self,
        id: String,
        name: &str,
        size: [f32; 2],
        look: Option<&Look>,
    ) -> Result<Fragment, Error> {
        self.framed(id, name, size, look, |_| {})
    }

    /// A box with `filled` done to it, in a look such a box has.
    fn framed(
        self,
        id: String,
        name: &str,
        size: [f32; 2],
        look: Option<&Look>,
        filled: impl FnOnce(&mut ContainerNodeRec),
    ) -> Result<Fragment, Error> {
        let none = Look::default();
        let look = look.unwrap_or(&none);
        let mut frame = container(size, self.dyes(look, false)?);
        filled(&mut frame);
        let frame = Node::Container(frame);
        takes(&frame, look)?;
        Ok(Fragment {
            id,
            name: Some(name.to_owned()),
            node: frame,
            children: Vec::new(),
        })
    }

    /// An empty screen.
    pub fn screen(self, id: String, name: &str, size: [f32; 2]) -> Result<Fragment, Error> {
        let ground = Look {
            fill: Some("background".to_owned()),
            ..Look::default()
        };
        self.boxed(id, name, size, Some(&ground))
    }

    fn letters(self, words: &str) -> TextSpanNodeRec {
        let mut text = NodeFactory::new().create_text_span_node();
        let letters = self.body();
        text.text = words.to_owned();
        text.text_style.font_family = SANS.to_owned();
        text.text_style.font_size = letters.size as f32;
        text.text_style.line_height = TextLineHeight::Factor(LINE);
        text
    }

    /// Gives a text the look asked for.
    pub fn sets(self, text: &mut TextSpanNodeRec, look: &Look) -> Result<(), Error> {
        if let Some(fill) = &look.fill {
            text.fills = self.paints(fill)?;
        }
        self.shapes(text, look)
    }

    /// What of a look says how letters stand and not their colour.
    pub fn shapes(self, text: &mut TextSpanNodeRec, look: &Look) -> Result<(), Error> {
        has_only(look, OF_A_TEXT, "a text")?;
        if let Some(size) = look.size {
            text.text_style.font_size = size.max(1) as f32;
        }
        if let Some(weight) = look.weight {
            text.text_style.font_weight = FontWeight(weight.clamp(1, 1000));
        }
        if let Some(align) = look.align {
            text.text_align = match align {
                Side::Left => TextAlign::Left,
                Side::Center => TextAlign::Center,
                Side::Right => TextAlign::Right,
            };
        }
        if let Some(mono) = look.mono {
            text.text_style.font_family = match mono {
                true => MONO.to_owned(),
                false => SANS.to_owned(),
            };
        }
        if let Some(underline) = look.underline {
            text.text_style.text_decoration = underline.then(TextDecorationRec::underline);
        }
        if let Some(line) = look.line {
            text.text_style.line_height = TextLineHeight::Fixed(line.max(1) as f32);
        }
        if let Some(opacity) = opacity(look) {
            text.opacity = opacity;
        }
        Ok(())
    }

    /// What a look sets of a box, which is all but what is its words' own.
    pub fn dyes(self, look: &Look, has_a_border: bool) -> Result<PropPatch, Error> {
        let paints = |said: &Option<String>| said.as_ref().map(|said| self.paints(said));
        let strokes = paints(&look.border).transpose()?;
        let is_new = strokes.as_ref().is_some_and(|_| !has_a_border);
        let thick = look.thick.map(|thick| thick as f32);
        Ok(PropPatch {
            fills: paints(&look.fill).transpose()?,
            stroke_width: thick.or(is_new.then_some(1.)),
            strokes,
            corner_radius: look.corner.map(|corner| corner as f32),
            opacity: opacity(look),
            shadows: look.shadow.map(|floats| match floats {
                true => shadows(),
                false => Vec::new(),
            }),
            ..PropPatch::default()
        })
    }

    /// Has what was drawn on another ground wear the colours of this one: each that is one of the
    /// app's there is the one of that name here, and any other stays.
    pub fn turns(self, drawn: &mut Fragment, was_dark: bool) {
        if was_dark == self.is_dark {
            return;
        }
        for (paints, first) in worn(&mut drawn.node) {
            for paint in paints {
                let Paint::Solid(solid) = paint else {
                    continue;
                };
                let name = said(solid.color, was_dark, first);
                if let Some(Ok(Some(color))) = (!name.starts_with('#')).then(|| self.color(&name)) {
                    solid.color = color;
                }
            }
        }
        for child in &mut drawn.children {
            self.turns(child, was_dark);
        }
    }
}

/// What a button says, and how it is dressed.
pub struct Face<'a> {
    pub words: &'a str,
    /// Lucide's name for the icon before the words.
    pub icon: Option<&'a str>,
    pub kind: ButtonKind,
    pub wide: Option<f32>,
}

/// Some paints of a node, and the name their colour goes by first where the app has two for it.
type Worn<'a> = (&'a mut [Paint], &'static str);

fn worn(node: &mut Node) -> Vec<Worn<'_>> {
    fn both<'a>(
        fills: &'a mut Paints,
        strokes: &'a mut Paints,
        [inside, line]: [&'static str; 2],
    ) -> Vec<Worn<'a>> {
        vec![(&mut fills[..], inside), (&mut strokes[..], line)]
    }
    let of_a_box = [PRIMARY, BORDER];
    let of_lines = [FOREGROUND, FOREGROUND];
    match node {
        Node::Container(node) => both(&mut node.fills, &mut node.strokes, of_a_box),
        Node::Tray(node) => both(&mut node.fills, &mut node.strokes, of_a_box),
        Node::Rectangle(node) => both(&mut node.fills, &mut node.strokes, of_a_box),
        Node::Ellipse(node) => both(&mut node.fills, &mut node.strokes, of_a_box),
        Node::Path(node) => both(&mut node.fills, &mut node.strokes, of_lines),
        Node::Vector(node) => both(&mut node.fills, &mut node.strokes, of_lines),
        Node::TextSpan(node) => both(&mut node.fills, &mut node.strokes, of_lines),
        Node::Line(node) => vec![(&mut node.strokes[..], BORDER)],
        Node::AttributedText(node) => {
            let mut worn = both(&mut node.fills, &mut node.strokes, of_lines);
            let runs = node.attributed_string.runs.iter_mut();
            let runs = runs.filter_map(|run| run.fills.as_deref_mut());
            worn.extend(runs.map(|paints| (paints, FOREGROUND)));
            worn
        }
        _ => Vec::new(),
    }
}

fn opacity(look: &Look) -> Option<f32> {
    look.opacity.map(|part| part.min(100) as f32 / 100.)
}

/// The shadow under what floats over a screen: gpui's `shadow_lg`, which the app's menus have.
fn shadows() -> Vec<FilterShadowEffect> {
    let cast = |dy, blur, spread| {
        FilterShadowEffect::DropShadow(FeShadow {
            dx: 0.,
            dy,
            blur,
            spread,
            color: CGColor::from_rgba(0, 0, 0, 26),
            active: true,
        })
    };
    vec![cast(10., 15., -3.), cast(4., 6., -4.)]
}

/// An icon in the square it is drawn for, whose lines go by Lucide's name for it.
fn icon_in(
    [id, traced]: [String; 2],
    name: &str,
    lucide: &str,
    size: f32,
    color: Paints,
) -> Result<Fragment, Error> {
    let mut icon = lines::icon(lucide, size)?;
    icon.strokes = color;
    Ok(Fragment {
        id,
        name: Some(name.to_owned()),
        node: Node::Container(container([size, size], PropPatch::default())),
        children: vec![Fragment {
            id: traced,
            name: Some(lucide.to_owned()),
            node: Node::Vector(icon),
            children: Vec::new(),
        }],
    })
}

/// The most any button keeps free on either side of its words, its border with it.
pub const SIDES: f32 = spacing::BLOCK as f32 + 1.;

/// What is between a button's icon and its words.
const APART: f32 = spacing::SM as f32;

/// The height of a line of words to their size, as the app's own designs set it.
const LINE: f32 = 1.4;

/// A box that shows nothing of itself but `look`.
fn container([wide, high]: [f32; 2], look: PropPatch) -> ContainerNodeRec {
    let mut made = NodeFactory::new().create_container_node();
    made.fills = look.fills.unwrap_or_default();
    made.strokes = look.strokes.unwrap_or_default();
    made.stroke_width = StrokeWidth::Uniform(look.stroke_width.unwrap_or_default());
    made.corner_radius = RectangularCornerRadius::circular(look.corner_radius.unwrap_or_default());
    made.opacity = look.opacity.unwrap_or(1.);
    made.effects.shadows = look.shadows.unwrap_or_default();
    made.layout_dimensions.layout_target_width = Some(wide);
    made.layout_dimensions.layout_target_height = Some(high);
    made
}

/// Whether something in this colour is dark, as eyes weigh the three lights.
pub fn is_dark(color: CGColor) -> bool {
    let [r, g, b] = [color.r, color.g, color.b].map(f32::from);
    0.299 * r + 0.587 * g + 0.114 * b < 128.
}

/// The app's colours by their names, light and dark. They are turned into Grida's once: a colour is asked
/// for, or for its name, at every node that is told.
static COLORS: LazyLock<[Vec<(&str, CGColor)>; 2]> = LazyLock::new(|| {
    [false, true].map(|is_dark| {
        let part = |part: f32| (part.clamp(0., 1.) * 255.).round() as u8;
        let named = palette(is_dark).named().into_iter();
        let named = named.map(|(name, color)| {
            let [r, g, b, a] = color.map(part);
            (name, CGColor::from_rgba(r, g, b, a))
        });
        named.collect()
    })
});

fn colors(is_dark: bool) -> &'static [(&'static str, CGColor)] {
    let [light, dark] = &*COLORS;
    match is_dark {
        true => dark,
        false => light,
    }
}

/// The colour a node is filled with, where one shows.
pub fn ground(node: &Node) -> Option<CGColor> {
    let fills = match node {
        Node::Container(node) => &node.fills,
        Node::Tray(node) => &node.fills,
        Node::Rectangle(node) => &node.fills,
        _ => return None,
    };
    solid(fills)
}

pub fn solid(paints: &Paints) -> Option<CGColor> {
    let seen = paints.as_slice().iter().rev();
    seen.filter(|paint| paint.active())
        .find_map(|paint| match paint {
            Paint::Solid(solid) if solid.color.a > 127 => Some(solid.color),
            _ => None,
        })
}

/// How a colour is said: by its name where the app has one for it, else by its digits.
pub fn said(color: CGColor, is_dark: bool, first: &str) -> String {
    let is_plain = |name: &str| !matches!(name, "accent" | "link") && !name.starts_with("sidebar");
    let named = colors(is_dark).iter();
    let named = named.filter(|(name, value)| *value == color && is_plain(name));
    let mut names = named.map(|(name, _)| *name);
    let preferred = names.clone().find(|name| *name == first);
    match preferred.or_else(|| names.next()) {
        Some(name) => name.to_owned(),
        None => format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b),
    }
}

/// Puts a node where it is to stand in what holds it, or leaves that to the flow it stands in.
pub fn set_down(node: &mut Node, at: Option<[f32; 2]>) {
    let positioning = match at {
        Some(_) => LayoutPositioning::Absolute,
        None => LayoutPositioning::Auto,
    };
    let child = Some(LayoutChildStyle {
        layout_grow: 0.,
        layout_positioning: positioning,
    });
    let [x, y] = at.unwrap_or_default();
    match node {
        Node::Container(node) => {
            node.position = LayoutPositioningBasis::Cartesian(CGPoint { x, y });
            node.layout_child = child;
        }
        Node::TextSpan(node) => {
            node.transform.set_translation(x, y);
            node.layout_child = child;
        }
        Node::AttributedText(node) => node.layout_child = child,
        Node::Rectangle(node) => node.layout_child = child,
        Node::Ellipse(node) => node.layout_child = child,
        Node::Polygon(node) => node.layout_child = child,
        Node::RegularPolygon(node) => node.layout_child = child,
        Node::RegularStarPolygon(node) => node.layout_child = child,
        Node::Line(node) => node.layout_child = child,
        Node::Image(node) => node.layout_child = child,
        Node::Path(node) => node.layout_child = child,
        Node::Vector(node) => node.layout_child = child,
        Node::MarkdownEmbed(node) => node.layout_child = child,
        Node::HTMLEmbed(node) => node.layout_child = child,
        _ => {}
    }
}
