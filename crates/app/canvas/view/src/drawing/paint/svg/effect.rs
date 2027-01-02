//! What Grida does with a shape past painting it: its shadows, the blur of it and of what lies behind
//! it, glass and grain, each as the filters SVG has for it.
//!
//! The app makes the pixels of a filter for all the filter covers, in sight or not, and they are what
//! a picture costs. So a page only notes its filters, and each is written down for what of the
//! picture is made ([`Filter::write`]).
use super::layer::{SOLID, UNDER};
use super::*;
use grida::cg::fe::NoiseEffectColors;
use grida::cg::fe::{FeGaussianBlur, FeLiquidGlass, FeNoiseEffect, FeProgressiveBlur};

/// How much of a picture a blur spreads over, in radii of it.
pub const SPREAD: f32 = 3.;

/// Each of the blurs that one which grows goes through is so many times the one before it.
const STEP: f32 = 2.2;

/// A filter less than this much of a point each way is seen by nobody.
const NOWHERE: f32 = 0.01;

/// A filter, in the space it `stands` in.
#[derive(PartialEq)]
pub(super) struct Filter {
    name: String,
    what: String,
    over: Reach,
    stands: AffineTransform,
    /// How far past what is seen of it what it is made of has to be there.
    looks: f32,
}

impl Filter {
    /// What of it a picture needs, and nothing where that is none of it.
    fn needed(&self, seen: &Seen) -> Option<Reach> {
        let needs = seen.from(self.looks).placed(&self.stands.inverse()?);
        needs.and(self.over)
    }

    /// How far past the picture that goes.
    pub fn past(&self, seen: &Seen) -> f32 {
        let needed = self.needed(seen);
        needed.map_or(0., |needed| needed.placed(&self.stands).past(seen.shows))
    }

    /// The filter for a picture.
    pub fn write(&self, seen: &Seen, file: &mut String) {
        let [left, top, ..] = self.over.0;
        let nowhere = Reach([left, top, left + NOWHERE, top + NOWHERE]);
        let over = self.needed(seen).unwrap_or(nowhere);
        let _ = write!(
            file,
            r#"<filter id="{}" filterUnits="userSpaceOnUse" {} color-interpolation-filters="sRGB">{}</filter>"#,
            self.name,
            over.said(),
            self.what
        );
    }
}

/// Grain as a shape is filled with it. To make it costs more than any other filter, so there is a
/// tile of it, laid over the shape again and again.
#[derive(PartialEq)]
pub(super) struct Grain {
    name: String,
    noise: FeNoiseEffect,
}

impl Grain {
    /// How many grains a tile is wide and high. With fewer one sees that it is the same again.
    const SIDE: f32 = 96.;

    /// How many pixels it is at most, or what is zoomed into so far that a grain is many of them
    /// would cost as much as all of the screen.
    const PIXELS: f32 = 512.;

    /// How far into the clouds a tile begins. Where the edges of pixels are those of grains a cloud
    /// is as bright as any other, and the finest grains would have all of theirs there.
    const INTO: f32 = 0.25;

    /// A tile for a picture of what is in `shows` at so many pixels to a unit.
    pub fn write(&self, shows: Reach, scale: f32, file: &mut String) {
        let noise = &self.noise;
        let size = noise.noise_size.max(0.5);
        let [wide, high] = shows.size();
        let most = wide.max(high).min(Self::PIXELS / scale);
        let side = (size * Self::SIDE).min(most).ceil();
        let rate = match noise.noise_size > 0. {
            true => (1. / noise.noise_size).clamp(0.005, 2.),
            false => 2.,
        };
        let (name, into) = (&self.name, Self::INTO);
        let _ = write!(
            file,
            r##"<filter id="{name}-of" filterUnits="userSpaceOnUse" x="{into}" y="{into}" width="{side}" height="{side}" color-interpolation-filters="sRGB"><feTurbulence type="fractalNoise" baseFrequency="{rate}" numOctaves="{}" seed="{}" stitchTiles="stitch"/>{}</filter><pattern id="{name}" patternUnits="userSpaceOnUse" width="{side}" height="{side}"><g transform="translate(-{into} -{into})"><rect x="{into}" y="{into}" width="{side}" height="{side}" filter="url(#{name}-of)"/></g></pattern>"##,
            noise.num_octaves.clamp(1, 8),
            noise.seed.trunc(),
            self.colored()
        );
    }

    /// What makes grains of Grida's colours of clouds.
    fn colored(&self) -> String {
        let density = self.noise.density.clamp(0., 1.);
        let sparse = ((1. - density) * 255.).round().max(64.) as u8;
        // How much is seen where a cloud is as bright as each of 256 steps.
        let between = |from: u8, to: u8, seen: f32| {
            let steps = (0..=255).map(|step| match (from..=to).contains(&step) {
                true => format!("{seen} "),
                false => "0 ".to_owned(),
            });
            let steps: String = steps.collect();
            format!(r#"<feFuncA type="discrete" tableValues="{steps}"/>"#)
        };
        let bright = r#"<feColorMatrix type="matrix" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 .2126 .7152 .0722 0 0" result="bright"/>"#;
        let grains = |color: CGColor, from: u8, to: u8, name: &str| {
            let (color, seen) = hue(color);
            format!(
                r#"<feComponentTransfer in="bright" result="{name}-where">{}</feComponentTransfer><feFlood flood-color="{color}" flood-opacity="{seen}"/><feComposite in2="{name}-where" operator="in" result="{name}"/>"#,
                between(from, to, 1.)
            )
        };
        match &self.noise.coloring {
            NoiseEffectColors::Mono { color } => {
                format!("{bright}{}", grains(*color, sparse, 255, "one"))
            }
            NoiseEffectColors::Duo { color1, color2 } => {
                let dark = ((1. - density) / 2. * 255.).round() as u8;
                let light = (127.5 + density / 2. * 255.).round() as u8;
                as_is!(
                    r#"{bright}{dark}{light}<feMerge><feMergeNode in="one"/><feMergeNode in="two"/></feMerge>"#,
                    bright = bright,
                    dark = grains(*color1, dark, 127, "one"),
                    light = grains(*color2, 128, light, "two")
                )
            }
            NoiseEffectColors::Multi { opacity } => {
                let vivid = |part: &str| {
                    format!(r#"<feFunc{part} type="linear" slope="2" intercept="-.5"/>"#)
                };
                format!(
                    "<feComponentTransfer>{}{}{}{}</feComponentTransfer>",
                    vivid("R"),
                    vivid("G"),
                    vivid("B"),
                    between(sparse, 255, *opacity)
                )
            }
        }
    }
}

/// How far past itself glass looks.
pub fn bends(glass: &FeLiquidGlass) -> f32 {
    let blur = if glass.blur_radius > 0.5 {
        glass.blur_radius * SPREAD
    } else {
        0.
    };
    glass.depth.max(1.) / 2. + blur + MARGIN
}

/// How far from what casts it a shadow is seen.
pub fn cast_far(shadow: &FeShadow) -> f32 {
    shadow.blur * SPREAD + shadow.spread.abs() + shadow.dx.abs() + shadow.dy.abs()
}

/// How far past itself a blur of what lies behind something looks.
pub fn spreads(blur: &FeBlur) -> f32 {
    match blur {
        FeBlur::Gaussian(_) => most(blur) * SPREAD,
        FeBlur::Progressive(_) => 0.,
    }
}

/// How wide a blur is where it is widest. One a file has as no number is none: there would be no end
/// to the blurs it is told in.
fn most(blur: &FeBlur) -> f32 {
    let (one, other) = match blur {
        FeBlur::Gaussian(blur) => (blur.radius, blur.radius),
        FeBlur::Progressive(blur) => (blur.radius, blur.radius2),
    };
    match one.is_finite() && other.is_finite() {
        true => one.max(other),
        false => 0.,
    }
}

/// What a filter blurred last, filled up where there is something in `of`, which it is a blur of. Past
/// the edge of a frame that lies on nothing there is nothing to blur, so a blur gets clear near it,
/// and what it is laid over would be seen through it, sharp.
fn filled(of: &str) -> String {
    format!(
        r#"<feOffset result="clear"/>{SOLID}<feComposite in2="{of}" operator="in" result="full"/><feMerge result="filled"><feMergeNode in="clear"/><feMergeNode in="full"/></feMerge>"#
    )
}

impl Page<'_> {
    /// Notes a filter of the space this is written in.
    pub fn filter(&mut self, over: Reach, looks: f32, what: String) -> String {
        let stands = self.space;
        self.filter_in(stands, over, looks, what)
    }

    fn filter_in(
        &mut self,
        stands: AffineTransform,
        over: Reach,
        looks: f32,
        what: String,
    ) -> String {
        self.made += 1;
        let name = format!("n{}", self.made);
        self.filters.push(Filter {
            name: name.clone(),
            what,
            over,
            stands,
            looks: looks * layer::scale(&stands) + self.around,
        });
        name
    }

    /// How the space this is written in is turned in the picture, where it is. The app's filters go
    /// along the edges of its pixels whatever they stand in.
    fn turn(&self) -> Option<AffineTransform> {
        let [[a, c, _], [b, d, _]] = self.space.matrix;
        let is_upright = b.abs() < 1e-5 && c.abs() < 1e-5 && a > 0. && d > 0.;
        let grows = layer::scale(&self.space);
        (!is_upright && grows > 0.).then(|| AffineTransform {
            matrix: [[a / grows, c / grows, 0.], [b / grows, d / grows, 0.]],
        })
    }

    /// `markup` through a filter, which `what` writes for a space turned so, over `over` of it. The
    /// space is turned back round the filter where it is turned.
    fn filtered(
        &mut self,
        markup: &str,
        over: Reach,
        looks: f32,
        what: impl FnOnce(&mut Self, &AffineTransform, Reach) -> String,
    ) -> String {
        let turn = self.turn().and_then(|turn| Some((turn, turn.inverse()?)));
        let Some((turn, back)) = turn else {
            let what = what(self, &AffineTransform::identity(), over);
            let name = self.filter(over, looks, what);
            return format!(r#"<g filter="url(#{name})">{markup}</g>"#);
        };
        let over = over.placed(&turn);
        let what = what(self, &turn, over);
        let name = self.filter_in(self.space.compose(&back), over, looks, what);
        format!(
            r#"<g transform="{}"><g filter="url(#{name})"><g transform="{}">{markup}</g></g></g>"#,
            matrix(&back),
            matrix(&turn)
        )
    }

    /// What `input` names as much wider on every side as `spread`, or narrower where that is less than
    /// nothing: each point gets as full as the fullest, or the emptiest, in a square round it, which is
    /// turned as `square` is.
    ///
    /// SVG has `feMorphology` for it, for which the app looks at every pixel of the square for every
    /// pixel of the picture: thousands of them where somebody looks closely. Here the picture is laid
    /// over itself moved on by 1 unit, by 2, by 4 and so on, until every point has met the whole square.
    /// The app moves it by whole pixels and loses part of one each time, so it is moved as often one
    /// way as the other, or it would stand aside.
    fn widened(spread: f32, input: &str, square: &AffineTransform) -> String {
        let mode = match spread > 0. {
            true => "lighten",
            false => "darken",
        };
        // How full a point is stands in it as a grey, as two points are told apart by their colours.
        let mut wide = as_is!(
            r#"<feColorMatrix type="matrix" in="{input}" values="0 0 0 1 0 0 0 0 1 0 0 0 0 1 0 0 0 0 0 1" result="wide"/>"#,
            input = input
        );
        for along in [[1., 0.], [0., 1.]] {
            let far = if spread.is_finite() { spread.abs() } else { 0. };
            let mut left = [far; 2];
            let mut met = 0.;
            while left[0].max(left[1]) > 0. {
                let back = usize::from(left[1] > left[0]);
                let by = left[back].min(met + 1.);
                let way = [by, -by][back];
                let [dx, dy] = gradient::put(square, along.map(|side| side * way)).map(short);
                let _ = write!(
                    wide,
                    r#"<feOffset in="wide" dx="{dx}" dy="{dy}"/><feBlend in2="wide" mode="{mode}" result="wide"/>"#
                );
                left[back] -= by;
                met += by;
            }
        }
        wide + r#"<feColorMatrix type="matrix" values="0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 1 0 0 0 0"/>"#
    }

    /// The shape of what `input` names, as the shadow has it: wider or narrower, melted and moved.
    fn cast(
        shadow: &FeShadow,
        input: &str,
        turn: &AffineTransform,
        square: &AffineTransform,
    ) -> String {
        let (mut cast, input) = match shadow.spread == 0. {
            true => (String::new(), format!(r#" in="{input}""#)),
            false => (Self::widened(shadow.spread, input, square), String::new()),
        };
        let (color, seen) = hue(shadow.color);
        let [dx, dy] = gradient::put(turn, [shadow.dx, shadow.dy]);
        let _ = write!(
            cast,
            r#"<feGaussianBlur{input} stdDeviation="{}"/><feOffset dx="{}" dy="{}" result="cast"/><feFlood flood-color="{color}" flood-opacity="{seen}"/><feComposite operator="in" in2="cast"/>"#,
            shadow.blur,
            short(dx),
            short(dy)
        );
        cast
    }

    fn cast_reach(shadow: &FeShadow, own: Reach) -> Reach {
        let [left, top, right, bottom] = own.out(shadow.blur * SPREAD + shadow.spread.abs()).0;
        Reach([
            left + shadow.dx,
            top + shadow.dy,
            right + shadow.dx,
            bottom + shadow.dy,
        ])
    }

    fn dropped(&mut self, edge: &Edge, shadow: &FeShadow) -> Piece {
        if let Some(grown) = edge.grown(shadow.spread).filter(|_| shadow.spread != 0.) {
            let shadow = FeShadow {
                spread: 0.,
                ..*shadow
            };
            return self.dropped(&grown, &shadow);
        }
        let reach = Self::cast_reach(shadow, edge.reach);
        let markup = self.filtered(
            &edge.element(r##"fill="#fff""##),
            reach.or(edge.reach),
            cast_far(shadow),
            |_, turn, _| Self::cast(shadow, "SourceAlpha", turn, turn),
        );
        Piece::new(markup, reach)
    }

    /// `write` with what it makes seen through filters that look so `far` past it.
    fn seen_from<T>(&mut self, far: f32, write: impl FnOnce(&mut Self) -> T) -> T {
        let around = self.around;
        self.around += far * layer::scale(&self.space);
        let written = write(self);
        self.around = around;
        written
    }

    /// What `write` makes, as a whole with the shadows `effects` has it cast.
    pub fn casting(
        &mut self,
        effects: &LayerEffects,
        write: impl FnOnce(&mut Self) -> Option<Piece>,
    ) -> Option<Piece> {
        let shadows = effects
            .shadows
            .iter()
            .rev()
            .filter_map(|shadow| match shadow {
                FilterShadowEffect::DropShadow(shadow) if shadow.active => Some(shadow),
                _ => None,
            });
        // Grida widens a shape along its own edges, and the whole of a node along the canvas's.
        let upright = AffineTransform::identity();
        let far = shadows.clone().map(cast_far).sum();
        let mut all = self.seen_from(far, write)?;
        let mut far = far;
        for shadow in shadows {
            far -= cast_far(shadow);
            let reach = Self::cast_reach(shadow, all.reach()).or(all.reach());
            let whole = self.laid(all);
            let markup = self.seen_from(far, |page| {
                page.filtered(&whole, reach, cast_far(shadow), |_, turn, _| {
                    as_is!(
                        r#"{cast}<feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge>"#,
                        cast = Self::cast(shadow, "SourceAlpha", turn, &upright)
                    )
                })
            });
            all = Piece::new(markup, reach);
        }
        Some(all)
    }

    pub fn inner(&mut self, edge: &Edge, shadow: &FeShadow) -> Piece {
        let far = cast_far(shadow);
        let markup = self.filtered(
            &edge.element(r##"fill="#fff""##),
            edge.reach.out(far),
            far,
            |_, turn, _| {
                format!(
                    r#"<feComponentTransfer in="SourceAlpha" result="hole"><feFuncA type="linear" slope="-1" intercept="1"/></feComponentTransfer>{}<feComposite operator="in" in2="SourceAlpha"/>"#,
                    Self::cast(shadow, "hole", turn, turn)
                )
            },
        );
        Piece::new(markup, edge.reach)
    }

    /// What `write` makes as a whole melted by `blur`, which a box `bounds` has.
    pub fn melted(
        &mut self,
        blur: &FeBlur,
        bounds: Rectangle,
        write: impl FnOnce(&mut Self) -> Option<Piece>,
    ) -> Option<Piece> {
        let far = most(blur) * SPREAD;
        let piece = self.seen_from(far, write)?;
        if far <= 0. {
            return Some(piece);
        }
        let reach = piece.reach().out(far);
        let whole = self.laid(piece);
        let markup = self.filtered(&whole, reach, far, |page, turn, over| {
            page.blur(blur, bounds, turn, over)
        });
        Some(Piece::new(markup, reach))
    }

    /// A blur as a filter over `over` has it, which stands in a space turned by `turn`.
    fn blur(
        &mut self,
        blur: &FeBlur,
        bounds: Rectangle,
        turn: &AffineTransform,
        over: Reach,
    ) -> String {
        match blur {
            FeBlur::Gaussian(FeGaussianBlur { radius }) => {
                format!(r#"<feGaussianBlur stdDeviation="{radius}"/>"#)
            }
            FeBlur::Progressive(blur) => self.growing(blur, bounds, turn, over),
        }
    }

    /// A blur that grows along a line across `bounds`: a few that are the same all over, each faded
    /// into the next, which together are all there is at every point.
    fn growing(
        &mut self,
        blur: &FeProgressiveBlur,
        bounds: Rectangle,
        turn: &AffineTransform,
        over: Reach,
    ) -> String {
        let [from, to] = [blur.start, blur.end].map(|end| {
            let at = [
                bounds.x + bounds.width * (end.x() + 1.) / 2.,
                bounds.y + bounds.height * (end.y() + 1.) / 2.,
            ];
            let [x, y] = gradient::put(turn, at);
            [x - over.0[0], y - over.0[1]]
        });
        let (least, most) = match blur.radius <= blur.radius2 {
            true => (blur.radius, blur.radius2),
            false => (blur.radius2, blur.radius),
        };
        let mut radii = vec![most];
        let mut radius = most / STEP;
        while radius > least.max(1.) {
            radii.push(radius);
            radius /= STEP;
        }
        if least < most {
            radii.push(least);
        }
        if blur.radius <= blur.radius2 {
            radii.reverse();
        }
        let along = |radius: f32| match most > least {
            true => (radius - blur.radius) / (blur.radius2 - blur.radius),
            false => 0.,
        };
        let [width, height] = over.size();
        let mut what = String::new();
        for (at, radius) in radii.iter().enumerate() {
            let stops = radii.iter().enumerate().map(|(other, radius)| {
                format!(
                    r##"<stop offset="{}" stop-color="#fff" stop-opacity="{}"/>"##,
                    along(*radius),
                    u8::from(other == at)
                )
            });
            let stops: String = stops.collect();
            let fades = self.define(|name| {
                format!(
                    r#"<linearGradient id="{name}" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}">{stops}</linearGradient>"#,
                    from[0], from[1], to[0], to[1]
                )
            });
            let cover = self.define(|name| {
                format!(
                    r#"<rect id="{name}" width="{width}" height="{height}" fill="url(#{fades})"/>"#
                )
            });
            // Less is none to the app, which would answer with nothing.
            let blurred = match *radius < 0.3 {
                true => "SourceGraphic".to_owned(),
                false => {
                    let _ = write!(
                        what,
                        r#"<feGaussianBlur in="SourceGraphic" stdDeviation="{radius}" result="b{at}"/>"#
                    );
                    format!("b{at}")
                }
            };
            let _ = write!(
                what,
                r##"<feImage href="#{cover}" x="{}" y="{}" width="{width}" height="{height}" result="c{at}"/><feComposite in="{blurred}" in2="c{at}" operator="in" result="p{at}"/>"##,
                over.0[0], over.0[1]
            );
            if let Some(before) = at.checked_sub(1) {
                let before = if before == 0 {
                    "p0".to_owned()
                } else {
                    format!("t{before}")
                };
                let _ = write!(
                    what,
                    r#"<feComposite in="p{at}" in2="{before}" operator="arithmetic" k2="1" k3="1" result="t{at}"/>"#
                );
            }
        }
        what
    }

    /// What lies behind a shape, blurred by `blur` where the shape is.
    fn behind(
        &mut self,
        edge: &Edge,
        blur: &FeBlur,
        bounds: Rectangle,
        is_edged: bool,
    ) -> Option<Piece> {
        if most(blur) <= 0. {
            return None;
        }
        let looks = spreads(blur);
        let far = most(blur) * SPREAD;
        // One that grows is of no more than what lies behind the box itself.
        let under = match blur {
            FeBlur::Gaussian(_) => UNDER.to_owned(),
            FeBlur::Progressive(_) => {
                // All of that, also where the picture shows a part of the box.
                self.beyond += far * layer::scale(&self.space);
                let clip = self.seen_from(far, |page| page.clip(edge, None));
                format!("<g {clip}>{UNDER}</g>")
            }
        };
        let over = edge.reach.out(looks);
        let blurred = self.filtered(&under, over, far, |page, turn, over| {
            let mut what = page.blur(blur, bounds, turn, over);
            if is_edged && matches!(blur, FeBlur::Gaussian(_)) {
                what.push_str(&filled("SourceGraphic"));
            }
            what
        });
        let clip = self.clip(edge, Some(over));
        Some(Piece::through(
            format!("<g {clip}>{blurred}</g>"),
            edge.element(r##"fill="#fff""##),
            edge.reach,
            looks,
        ))
    }

    /// What lies behind a box as it is through glass with its corners: blurred, bent near the edge,
    /// each colour a little further than the one before, and the light the edge throws back over it.
    fn glass(
        &mut self,
        edge: &Edge,
        glass: &FeLiquidGlass,
        bounds: Rectangle,
        radii: [f32; 4],
        is_edged: bool,
    ) -> Option<Piece> {
        let turn = self.turn().unwrap_or_else(AffineTransform::identity);
        let size = [bounds.width, bounds.height];
        let pictures = &self.painter.drawing.pictures;
        let lens = pictures.lens(glass, size, radii, &turn)?;
        let looks = bends(glass);
        let clip = self.clip(edge, Some(Reach::from(bounds)));
        // The app bends light by what a map says times how large a unit is, twice. So a unit of the
        // filter is as far as light is bent at most, and the map says how much of that.
        let far = lens.far;
        let grown = |by: f32| AffineTransform {
            matrix: [[by, 0., 0.], [0., by, 0.]],
        };
        let over = Reach::from(bounds)
            .out(looks)
            .placed(&turn)
            .placed(&grown(1. / far));
        let back = turn.inverse()?;
        let stands = self.space.compose(&back).compose(&grown(far));
        // The app ends where it is to bend a layer that it cut, since that is smaller than the filter.
        // Laid over nothing it is as large.
        let mut what =
            r#"<feMerge result="under"><feMergeNode in="SourceGraphic"/></feMerge>"#.to_owned();
        let mut source = "under";
        if glass.blur_radius > 0.5 {
            let _ = write!(
                what,
                r#"<feGaussianBlur in="under" stdDeviation="{}" result="blurred"/>"#,
                glass.blur_radius / far
            );
            source = "blurred";
            if is_edged {
                what.push_str(&filled("under"));
                source = "filled";
            }
        }
        // Where the maps stand: they are drawn as the box is turned, in a box that is not.
        let [left, top, ..] = over.0;
        let [wide, high] = over.size();
        let placed = {
            AffineTransform {
                matrix: [[1., 0., -left], [0., 1., -top]],
            }
        }
        .compose(&grown(1. / far))
        .compose(&turn);
        for (at, bent) in lens.bent.iter().enumerate() {
            let map = self.define(|name| {
                format!(
                    r#"<g id="{name}"><g transform="{}"><image {} preserveAspectRatio="none" href="{bent}"/></g></g>"#,
                    matrix(&placed),
                    Reach::from(bounds).said()
                )
            });
            let _ = write!(
                what,
                r##"<feFlood flood-color="#808080" result="still"/><feImage href="#{map}" x="{left}" y="{top}" width="{wide}" height="{high}" result="map"/><feMerge result="m{at}"><feMergeNode in="still"/><feMergeNode in="map"/></feMerge><feDisplacementMap in="{source}" in2="m{at}" scale="1" xChannelSelector="R" yChannelSelector="G"/>"##
            );
            if lens.bent.len() > 1 {
                // Only the one colour of it.
                let rows = (0..4).map(|row| match row {
                    3 => "0 0 0 1 0 ",
                    _ if row != at => "0 0 0 0 0 ",
                    0 => "1 0 0 0 0 ",
                    1 => "0 1 0 0 0 ",
                    _ => "0 0 1 0 0 ",
                });
                let rows: String = rows.collect();
                let _ = write!(
                    what,
                    r#"<feColorMatrix type="matrix" values="{rows}" result="c{at}"/>"#
                );
            }
        }
        if lens.bent.len() > 1 {
            what.push_str(r#"<feComposite in="c0" in2="c1" operator="arithmetic" k2="1" k3="1" result="two"/><feComposite in="two" in2="c2" operator="arithmetic" k2="1" k3="1"/>"#);
        }
        let filter = self.filter_in(stands, over, looks / far, what);
        let to_filter = grown(1. / far).compose(&turn);
        let from_filter = back.compose(&grown(far));
        let mut markup = format!(
            r#"<g {clip}><g transform="{}"><g filter="url(#{filter})"><g transform="{}">{UNDER}</g></g></g>"#,
            matrix(&from_filter),
            matrix(&to_filter),
        );
        if let Some(light) = &lens.edge {
            let _ = write!(
                markup,
                r#"<image {} preserveAspectRatio="none" href="{light}"/>"#,
                Reach::from(bounds).said()
            );
        }
        markup.push_str("</g>");
        let bare = edge.element(r##"fill="#fff""##);
        Some(Piece::through(markup, bare, edge.reach, looks))
    }

    /// What lies behind a shape in `bounds`, as the node shows it.
    pub fn seen_through(&mut self, edge: &Edge, set: &Set<'_>, bounds: Rectangle) -> Option<Piece> {
        let Set {
            effects, is_edged, ..
        } = *set;
        let glass = effects.glass.as_ref().filter(|glass| glass.active);
        if let Some((glass, radii)) = glass.zip(set.radii) {
            return self.glass(edge, glass, bounds, radii, is_edged);
        }
        let blur = effects.backdrop_blur.as_ref().filter(|blur| blur.active)?;
        self.behind(edge, &blur.blur, bounds, is_edged)
    }

    pub fn grain(&mut self, edge: &Edge, noise: &FeNoiseEffect) -> Piece {
        self.made += 1;
        let name = format!("n{}", self.made);
        let fill = edge.element(&format!(r#"fill="url(#{name})""#));
        self.grains.push(Grain {
            name,
            noise: *noise,
        });
        let grain = Piece::new(fill, edge.reach);
        match mode(noise.blend_mode) {
            Some(mode) => self.mixed(grain, mode),
            None => grain,
        }
    }

    /// The shadows a shape itself casts.
    pub fn shadows(&mut self, edge: &Edge, effects: &LayerEffects) -> Option<Piece> {
        let shadows = effects.shadows.iter().filter_map(|shadow| match shadow {
            FilterShadowEffect::DropShadow(shadow) if shadow.active => Some(shadow),
            _ => None,
        });
        shadows.fold(None, |all, shadow| {
            Piece::over(all, Some(self.dropped(edge, shadow)))
        })
    }

    /// The shadows that fall into a shape.
    pub fn inner_shadows(&mut self, edge: &Edge, effects: &LayerEffects) -> Option<Piece> {
        let shadows = effects.shadows.iter().filter_map(|shadow| match shadow {
            FilterShadowEffect::InnerShadow(shadow) if shadow.active => Some(shadow),
            _ => None,
        });
        shadows.fold(None, |all, shadow| {
            Piece::over(all, Some(self.inner(edge, shadow)))
        })
    }
}
