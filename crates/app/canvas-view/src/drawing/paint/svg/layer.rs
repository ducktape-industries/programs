//! What a picture is put together of. Most of it is laid over what is under it, as SVG does by
//! itself. But a node may be mixed into what is under it, and glass and a blur behind a node show
//! that once more: of what is under the picture too, which none of it can see. So a picture is a few
//! layers until all that is under them is told, and what stands round several of them, such as a
//! cut, stands round each.
use super::*;

/// Where the markup of a layer has what is under it once more.
pub(super) const UNDER: &str = "<under/>";

/// How many layers are drawn for one that shows what is under it, at most: of those, each may show
/// what is under it too, so a stack of glass would double with each pane.
const MOST: usize = 64;

/// Makes all there is of something as it is seen where it is not clear.
pub(super) const SOLID: &str =
    r#"<feComponentTransfer><feFuncA type="linear" slope="255"/></feComponentTransfer>"#;

/// What the element of a layer has where it may say how much of the layer is needed, before the
/// number of its [`Near`]. No word of a canvas has it, as `<` is written another way there.
const NEAR: &str = "<near ";

/// What a picture shows of what is written.
pub(super) struct Seen {
    pub shows: Reach,
    /// How far off a part of it may be shown once more.
    pub beyond: f32,
    /// How far past it anything is looked for at most.
    pub most: f32,
}

impl Seen {
    /// Where all is that has a part in it, for what looks at as much as `looks` past itself.
    pub fn from(&self, looks: f32) -> Reach {
        self.shows.out((looks + self.beyond).min(self.most))
    }
}

/// How much of a layer is needed. The app makes one as large as all that is in it, in sight or not,
/// but cuts it past three times the size of the picture from where the layer round it begins. So
/// where several that begin far off stand in each other, it would cut off what is in sight.
#[derive(PartialEq)]
pub(super) struct Near {
    /// The space its element is in.
    stands: AffineTransform,
    /// All that is in it, where that is known.
    holds: Option<Reach>,
    /// What its element lets through.
    leaves: Reach,
    /// How far past what is seen of it what is round it looks.
    looks: f32,
}

impl Near {
    /// What of it is needed: all of it, a part, or nothing.
    fn needed(&self, seen: &Seen) -> Option<Reach> {
        let needs = seen
            .from(self.looks + MARGIN)
            .placed(&self.stands.inverse()?);
        let all = self.holds.filter(|holds| needs.holds(*holds, 0.));
        all.or_else(|| needs.and(self.leaves.out(MARGIN)))
    }

    /// How far past the picture that goes.
    pub fn past(&self, seen: &Seen) -> f32 {
        let needed = self.needed(seen);
        needed.map_or(0., |needed| needed.placed(&self.stands).past(seen.shows))
    }

    /// What its element says for a picture, and the filter that names.
    fn write(&self, at: usize, seen: &Seen, file: &mut String) -> String {
        let Some(needed) = self.needed(seen) else {
            return r#" display="none""#.to_owned();
        };
        if self.holds == Some(needed) {
            return String::new();
        }
        let _ = write!(
            file,
            r#"<filter id="near{at}" filterUnits="userSpaceOnUse" {} color-interpolation-filters="sRGB"><feOffset/></filter>"#,
            needed.said()
        );
        format!(r#" filter="url(#near{at})""#)
    }
}

/// `words` with each layer of them as near as a picture needs it.
pub(super) fn put_near(words: &str, nears: &[Near], seen: &Seen, file: &mut String) {
    let said = { nears.iter().enumerate() }.map(|(at, near)| near.write(at, seen, file));
    let said: Vec<String> = said.collect();
    let mut parts = words.split(NEAR);
    file.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let Some((at, rest)) = part.split_once('>') else {
            continue;
        };
        let near = { at.parse::<usize>().ok() }.and_then(|at| said.get(at));
        file.push_str(near.map_or("", String::as_str));
        file.push_str(rest);
    }
}

/// Markup, and where it draws.
#[derive(Clone, Default)]
pub(super) struct Piece(Vec<Layer>);

#[derive(Clone)]
struct Layer {
    markup: String,
    reach: Reach,
    lies: Lies,
}

/// How a layer lies on what is under it.
#[derive(Clone)]
enum Lies {
    Over,
    Mixed(&'static str),
    /// It shows that, and nothing where that is nothing.
    Through {
        /// The same all white, for where it is.
        bare: String,
        /// From the space of its markup, at the place that has what is under it, to its own.
        from: AffineTransform,
        /// How far past itself it looks.
        looks: f32,
    },
}

impl Layer {
    /// Where all stands that it shows, its own and what is under it.
    fn sees(&self) -> Reach {
        match &self.lies {
            Lies::Through { looks, .. } => self.reach.out(*looks),
            _ => self.reach,
        }
    }

    fn within(self, element: &str) -> Self {
        let within = |markup: &str| format!("<g {element}>{markup}</g>");
        Layer {
            markup: within(&self.markup),
            lies: match self.lies {
                Lies::Through { bare, from, looks } => Lies::Through {
                    bare: within(&bare),
                    from,
                    looks,
                },
                lies => lies,
            },
            ..self
        }
    }
}

impl Piece {
    pub fn new(markup: String, reach: Reach) -> Self {
        Piece(vec![Layer {
            markup,
            reach,
            lies: Lies::Over,
        }])
    }

    /// One that shows what is under it in the place of [`UNDER`], as far as `looks` past itself.
    pub fn through(markup: String, bare: String, reach: Reach, looks: f32) -> Self {
        let from = AffineTransform::identity();
        Piece(vec![Layer {
            markup,
            reach,
            lies: Lies::Through { bare, from, looks },
        }])
    }

    pub fn reach(&self) -> Reach {
        let reaches = self.0.iter().map(|layer| layer.reach);
        reaches.reduce(Reach::or).unwrap_or(Reach([0.; 4]))
    }

    /// Where all stands that it shows, its own and what is under it.
    pub fn sees(&self) -> Reach {
        let all = self.0.iter().map(Layer::sees);
        all.reduce(Reach::or).unwrap_or(Reach([0.; 4]))
    }

    /// Whether it looks the same whatever is under it.
    pub fn is_plain(&self) -> bool {
        self.0.iter().all(|layer| matches!(layer.lies, Lies::Over))
    }

    /// As it looks where what is under it is not known.
    pub fn without_what_is_under(mut self) -> Option<Self> {
        self.0
            .retain(|layer| !matches!(layer.lies, Lies::Through { .. }));
        (!self.0.is_empty()).then_some(self)
    }

    pub fn over(under: Option<Self>, top: Option<Self>) -> Option<Self> {
        let (mut all, top) = match (under, top) {
            (Some(under), Some(top)) => (under, top),
            (under, top) => return under.or(top),
        };
        for layer in top.0 {
            match all.0.last_mut() {
                Some(last) if matches!((&last.lies, &layer.lies), (Lies::Over, Lies::Over)) => {
                    last.markup.push_str(&layer.markup);
                    last.reach = last.reach.or(layer.reach);
                }
                _ => all.0.push(layer),
            }
        }
        Some(all)
    }

    /// The same in the space it is `placed` in.
    pub fn placed(self, placed: &AffineTransform) -> Self {
        let element = format!(r#"transform="{}""#, matrix(placed));
        let grows = scale(placed);
        let layers = self.0.into_iter().map(|layer| {
            let mut layer = layer.within(&element);
            layer.reach = layer.reach.placed(placed);
            if let Lies::Through { from, looks, .. } = &mut layer.lies {
                *from = placed.compose(from);
                *looks *= grows;
            }
            layer
        });
        Piece(layers.collect())
    }

    /// What of it is left by `element`, which lets nothing through past `reach`.
    pub fn cut(self, element: &str, reach: Reach) -> Option<Self> {
        let left = self.0.into_iter().filter_map(|layer| {
            let reach = layer.reach.and(reach)?;
            let layer = layer.within(element);
            Some(Layer { reach, ..layer })
        });
        let left: Vec<Layer> = left.collect();
        (!left.is_empty()).then_some(Piece(left))
    }
}

impl Page<'_> {
    /// What an element that makes a layer says besides, for the layer to be no larger than what is seen
    /// of it. All that is in it is `holds`, if that is known, and it lets through what is in `leaves`.
    pub fn near(&mut self, holds: Option<Reach>, leaves: Reach) -> String {
        self.nears.push(Near {
            stands: self.space,
            holds,
            leaves,
            looks: self.around,
        });
        format!("{NEAR}{}>", self.nears.len() - 1)
    }

    /// Each layer of `piece` as `faint` as that.
    pub fn each_faded(&mut self, piece: Piece, faint: f32) -> Piece {
        if faint >= 1. {
            return piece;
        }
        let reach = piece.reach();
        let element = format!(r#"opacity="{faint}"{}"#, self.near(Some(reach), reach));
        let layers = { piece.0.into_iter() }.map(|layer| layer.within(&element));
        Piece(layers.collect())
    }

    /// `element` round all of `piece`. What of that shows what is under it shows only what of the
    /// piece itself is.
    pub fn within(&mut self, piece: Piece, element: &str) -> Piece {
        let reach = piece.reach();
        let near = self.near(Some(reach), reach);
        let markup = format!("<g {element}{near}>{}</g>", self.laid(piece));
        Piece::new(markup, reach)
    }

    /// `piece` as a whole mixed into what is under it.
    pub fn mixed(&mut self, piece: Piece, mode: &'static str) -> Piece {
        let reach = piece.reach();
        Piece(vec![Layer {
            markup: self.laid(piece),
            reach,
            lies: Lies::Mixed(mode),
        }])
    }

    /// The markup of a few layers, each over those before it.
    pub fn laid(&mut self, piece: Piece) -> String {
        let is_seen_through = |layer: &Layer| matches!(layer.lies, Lies::Through { .. });
        let are_seen_again = piece.0.iter().any(is_seen_through);
        let mut all = String::new();
        // What is under the next one: how it is drawn once more, where, and at what cost.
        let mut under: Vec<(String, Reach, usize)> = Vec::new();
        for layer in piece.0 {
            let sees = layer.sees();
            let Layer {
                mut markup,
                reach,
                lies,
            } = layer;
            let mut costs = 1;
            if let Lies::Through { from, looks, .. } = &lies {
                let seen = under
                    .iter()
                    .filter(|(_, other, _)| other.and(sees).is_some());
                costs += seen.clone().map(|(.., costs)| costs).sum::<usize>();
                let again = match from.inverse().filter(|_| costs <= MOST) {
                    Some(back) => {
                        let seen: String = seen.map(|(markup, ..)| markup.as_str()).collect();
                        self.beyond += looks;
                        format!(r#"<g transform="{}">{seen}</g>"#, matrix(&back))
                    }
                    None => String::new(),
                };
                markup = markup.replace(UNDER, &again);
            }
            if are_seen_again {
                markup = self.named(&markup);
            }
            if let Lies::Mixed(mode) = lies {
                let near = self.near(Some(reach), reach);
                markup = format!(r#"<g style="mix-blend-mode:{mode}"{near}>{markup}</g>"#);
            }
            all.push_str(&markup);
            if are_seen_again {
                under.push((markup, reach, costs));
            }
        }
        all
    }

    /// Writes `markup` down once, and answers what draws it each time.
    fn named(&mut self, markup: &str) -> String {
        let name = self.define(|name| format!(r#"<g id="{name}">{markup}</g>"#));
        format!(r##"<use href="#{name}"/>"##)
    }

    /// `piece` with what is `under` it, as far as there is any of `piece`. Laid over `under` once
    /// more, as the app does with a picture, it looks as `piece` does on it.
    pub fn with_what_is_under(&mut self, under: Option<Piece>, piece: Piece) -> Piece {
        let reach = piece.reach();
        let mut bare = String::new();
        let layers = piece.0.into_iter().map(|layer| match &layer.lies {
            Lies::Through { bare: all, .. } => {
                bare.push_str(all);
                layer
            }
            _ => {
                let markup = self.named(&layer.markup);
                bare.push_str(&markup);
                Layer { markup, ..layer }
            }
        });
        let layers = Piece(layers.collect());
        let all = Piece::over(under, Some(layers)).unwrap_or_default();
        let all = self.laid(all);
        let solid = self.filter(reach, 0., SOLID.to_owned());
        let mask = self.define(|name| {
            format!(
                r#"<mask id="{name}" maskUnits="userSpaceOnUse" {} style="mask-type:alpha"><g filter="url(#{solid})">{bare}</g></mask>"#,
                reach.out(MARGIN).said()
            )
        });
        // A layer is as large as what is in it, and more may be under the piece than is seen of it.
        let whole = self.filter(reach.out(MARGIN), 0., "<feOffset/>".to_owned());
        let markup = format!(r#"<g filter="url(#{whole})" mask="url(#{mask})">{all}</g>"#);
        Piece::new(markup, reach)
    }
}

/// How much longer a length is in the space something is `placed` in.
pub(super) fn scale(placed: &AffineTransform) -> f32 {
    let [[a, c, _], [b, d, _]] = placed.matrix;
    (a * d - b * c).abs().sqrt()
}
