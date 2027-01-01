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
const SOLID: &str =
    r#"<feComponentTransfer><feFuncA type="linear" slope="255"/></feComponentTransfer>"#;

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

    /// Each layer of it as `faint` as that.
    pub fn faded(self, faint: f32) -> Self {
        if faint >= 1. {
            return self;
        }
        let element = format!(r#"opacity="{faint}""#);
        let layers = self.0.into_iter().map(|layer| layer.within(&element));
        Piece(layers.collect())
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
    /// `element` round all of `piece`. What of that shows what is under it shows only what of the
    /// piece itself is.
    pub fn within(&mut self, piece: Piece, element: &str) -> Piece {
        let reach = piece.reach();
        Piece::new(format!("<g {element}>{}</g>", self.laid(piece)), reach)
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
            let Layer {
                mut markup,
                reach,
                lies,
            } = layer;
            let mut costs = 1;
            if let Lies::Through { from, looks, .. } = &lies {
                let sees = reach.out(*looks);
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
                markup = format!(r#"<g style="mix-blend-mode:{mode}">{markup}</g>"#);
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
