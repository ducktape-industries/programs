//! The host appearance expressed as a GPUI global and GPUI color tokens.
use gpui::{FontWeight, Global, Hsla, Rgba};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub sidebar: Hsla,
    pub sidebar_foreground: Hsla,
    pub sidebar_muted: Hsla,
    pub sidebar_raised: Hsla,
    pub sidebar_border: Hsla,
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_raised: Hsla,
    pub code: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub foreground: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub accent_foreground: Hsla,
    pub primary: Hsla,
    pub primary_foreground: Hsla,
    pub link: Hsla,
    pub success: Hsla,
    pub success_soft: Hsla,
    pub warning: Hsla,
    pub warning_soft: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub highlight: Hsla,
    pub highlight_soft: Hsla,
    pub hover: Hsla,
    pub strong: FontWeight,
    pub tiles: [[Hsla; 2]; crate::Tint::ALL.len()],
}
impl Global for Theme {}
impl Theme {
    pub fn light() -> Self {
        Self::of(false, design::palette(false), design::weight::STRONG)
    }
    pub fn dark() -> Self {
        Self::of(true, design::palette(true), design::weight::STRONG)
    }
    pub fn from_host(dark: bool, colours: &[(String, [f32; 4])], strong: Option<f32>) -> Self {
        let mut palette = *design::palette(dark);
        for (name, colour) in colours {
            palette.set(name, *colour);
        }
        let strong = strong.map_or(design::weight::STRONG, f64::from);
        Self::of(dark, &palette, strong)
    }
    pub fn of(dark: bool, palette: &design::Palette, strong: f64) -> Self {
        let color = |[r, g, b, a]: design::Color| Hsla::from(Rgba { r, g, b, a });
        Self {
            dark,
            sidebar: color(palette.sidebar),
            sidebar_foreground: color(palette.sidebar_foreground),
            sidebar_muted: color(palette.sidebar_muted),
            sidebar_raised: color(palette.sidebar_raised),
            sidebar_border: color(palette.sidebar_border),
            background: color(palette.background),
            surface: color(palette.surface),
            surface_raised: color(palette.surface_raised),
            code: color(palette.code),
            border: color(palette.border),
            border_strong: color(palette.border_strong),
            foreground: color(palette.foreground),
            muted: color(palette.muted),
            faint: color(palette.faint),
            accent: color(palette.accent),
            accent_soft: color(palette.accent_soft),
            accent_foreground: color(palette.accent_foreground),
            primary: color(palette.primary),
            primary_foreground: color(palette.primary_foreground),
            link: color(palette.link),
            success: color(palette.success),
            success_soft: color(palette.success_soft),
            warning: color(palette.warning),
            warning_soft: color(palette.warning_soft),
            danger: color(palette.danger),
            danger_soft: color(palette.danger_soft),
            highlight: color(palette.highlight),
            highlight_soft: color(palette.highlight_soft),
            hover: color(palette.surface_raised),
            strong: FontWeight(strong as f32),
            tiles: crate::Tint::ALL
                .map(|tint| design::tile(tint.as_str(), dark, palette).map(color)),
        }
    }
    pub fn on_any_ground(&self) -> Self {
        let page = self.background;
        let washed = |color: Hsla| wash_that_reads_as(page.blend(color), page);
        Self {
            surface_raised: washed(self.surface_raised),
            accent_soft: washed(self.accent_soft),
            border: washed(self.border),
            border_strong: washed(self.border_strong),
            hover: washed(self.hover),
            ..*self
        }
    }
    pub fn ink_on(&self, fill: Hsla) -> Hsla {
        let apart = |ink: Hsla| {
            let [ink, fill] = [ink, fill].map(|color| {
                let Rgba { r, g, b, a } = Rgba::from(color);
                [r, g, b, a]
            });
            design::look::contrast_of(ink, fill)
        };
        match apart(self.background) >= apart(self.foreground) {
            true => self.background,
            false => self.foreground,
        }
    }
    pub fn tile(&self, tint: crate::Tint) -> [Hsla; 2] {
        self.tiles[tint as usize]
    }
}
const THICKEST_WASH: f32 = 0.5;

fn wash_that_reads_as(color: Hsla, page: Hsla) -> Hsla {
    let (color, page) = (Rgba::from(color), Rgba::from(page));
    let channels = [(page.r, color.r), (page.g, color.g), (page.b, color.b)];
    let as_thin_as = channels.map(|(from, to)| match to > from {
        true => (to - from) / (1. - from),
        false => (from - to) / from.max(f32::EPSILON),
    });
    let a = as_thin_as.into_iter().fold(0., f32::max).min(THICKEST_WASH);
    let [r, g, b] = channels.map(|(from, to)| match a > 0. {
        true => (from + (to - from) / a).clamp(0., 1.),
        false => from,
    });
    Hsla::from(Rgba { r, g, b, a })
}
impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::design::look::{Contrast, Greys, Look, Preset};

    #[test]
    fn words_on_a_strong_fill_are_the_ink_that_reads_on_it() {
        let (light, dark) = (Theme::light(), Theme::dark());
        assert_eq!(light.ink_on(light.danger), light.background);
        assert_eq!(dark.ink_on(dark.danger), dark.background);
        assert_eq!(dark.ink_on(light.danger), dark.foreground);
    }

    fn every_look() -> impl Iterator<Item = Theme> {
        Preset::ALL.iter().flat_map(|&preset| {
            Greys::ALL.iter().flat_map(move |&greys| {
                Contrast::ALL.iter().flat_map(move |&contrast| {
                    [true, false].map(|dark| {
                        let look = Look {
                            preset,
                            greys,
                            contrast,
                            ..Look::default()
                        };
                        Theme::of(dark, &look.palette(dark), look.strong())
                    })
                })
            })
        })
    }

    fn apart(one: Hsla, other: Hsla) -> f32 {
        let (one, other) = (Rgba::from(one), Rgba::from(other));
        [one.r - other.r, one.g - other.g, one.b - other.b]
            .map(f32::abs)
            .into_iter()
            .fold(0., f32::max)
    }

    #[test]
    fn a_line_or_a_fill_stands_as_far_off_a_lit_row_as_off_the_page() {
        for theme in every_look() {
            let (on, page) = (theme.on_any_ground(), theme.background);
            let kept = [
                (on.surface_raised, theme.surface_raised),
                (on.accent_soft, theme.accent_soft),
                (on.border, theme.border),
                (on.border_strong, theme.border_strong),
                (on.hover, theme.hover),
            ];
            for (washed, plain) in kept {
                assert!(
                    apart(page.blend(washed), plain) < 0.02,
                    "the same on the page"
                );
            }
            for washed in kept.map(|(washed, _)| washed).into_iter().chain([on.code]) {
                let off_the_page = apart(page.blend(washed), page);
                for row in [theme.surface, theme.surface_raised, theme.accent_soft] {
                    let off_the_row = apart(row.blend(washed), row);
                    assert!(
                        off_the_row > off_the_page * 0.4,
                        "{off_the_row} of {off_the_page}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_host_that_names_no_colours_gets_the_compiled_theme() {
        assert_eq!(Theme::from_host(true, &[], None), Theme::dark());
        assert_eq!(Theme::from_host(false, &[], None), Theme::light());
    }

    #[test]
    fn a_tint_has_the_tile_the_design_crate_gives_its_name() {
        let theme = Theme::dark();
        for tint in crate::Tint::ALL {
            let [ground, ink] = design::tile(tint.as_str(), true, design::palette(true))
                .map(|[r, g, b, a]| Hsla::from(Rgba { r, g, b, a }));
            assert_eq!(theme.tile(tint), [ground, ink], "{tint:?}");
        }
        assert_eq!(
            theme.tile(crate::Tint::Green),
            [theme.success_soft, theme.success]
        );
        assert_eq!(
            theme.tile(crate::Tint::None),
            [theme.surface_raised, theme.foreground]
        );
    }

    #[test]
    fn the_host_look_paints_every_colour_it_names_and_skips_the_rest() {
        let paper = design::Look {
            preset: design::look::Preset::Paper,
            emphasis: design::look::Emphasis::Regular,
            ..design::Look::default()
        };
        let palette = paper.palette(false);
        let mut colours: Vec<(String, [f32; 4])> = palette
            .named()
            .into_iter()
            .map(|(name, colour)| (name.to_owned(), colour))
            .collect();
        colours.push(("glow".to_owned(), [1.; 4]));
        let told = Theme::from_host(false, &colours, Some(paper.strong() as f32));
        assert_eq!(told, Theme::of(false, &palette, design::weight::REGULAR));
        assert_eq!(told.strong, FontWeight(400.));
    }
}
