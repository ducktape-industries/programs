//! The looks a person picks in Settings › Appearance: five presets and the
//! tune steps over them, each a pure function from the pick to a palette.
use crate::{Color, LIGHT, Palette, hex, wash, weight};

macro_rules! choice {
    ($(#[$doc:meta])* $name:ident default $default:ident { $($variant:ident = $key:literal,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant,)*
        }
        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
            pub fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => $key,)*
                }
            }
            pub fn from_key(key: &str) -> Option<Self> {
                match key {
                    $($key => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }
    };
}

choice! {
    /// The look a theme starts from.
    Preset default Original {
        Original = "original",
        Quiet = "quiet",
        Paper = "paper",
        Console = "console",
        Tiles = "tiles",
    }
}

choice! {
    /// The colour of what is chosen, links and the main button.
    Accent default Preset {
        Preset = "preset",
        Ink = "ink",
        Indigo = "indigo",
        Terracotta = "terracotta",
        Green = "green",
        Blue = "blue",
        Purple = "purple",
    }
}

choice! {
    /// The tint of backgrounds, lines and text.
    Greys default Neutral {
        Warm = "warm",
        Neutral = "neutral",
        Cool = "cool",
    }
}

choice! {
    /// How far secondary text, lines and raised fills stand from what they sit on.
    Contrast default Standard {
        Soft = "soft",
        Standard = "standard",
        Crisp = "crisp",
    }
}

choice! {
    /// The weight of unread rooms and headings.
    Emphasis default Medium {
        Regular = "regular",
        Medium = "medium",
    }
}

/// One person's pick: a preset and the tune over it. The default is the original look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Look {
    pub preset: Preset,
    pub accent: Accent,
    pub greys: Greys,
    pub contrast: Contrast,
    pub emphasis: Emphasis,
}

impl Look {
    pub fn palette(&self, dark: bool) -> Palette {
        let mut palette = self.preset.palette(dark);
        tint(&mut palette, self.greys);
        set_contrast(&mut palette, self.contrast, dark);
        set_accent(&mut palette, self.accent, dark);
        palette
    }

    pub fn strong(&self) -> f64 {
        match self.emphasis {
            Emphasis::Regular => weight::REGULAR,
            Emphasis::Medium => weight::STRONG,
        }
    }

    pub fn pairs(&self) -> [(&'static str, &'static str); 5] {
        [
            ("preset", self.preset.key()),
            ("accent", self.accent.key()),
            ("greys", self.greys.key()),
            ("contrast", self.contrast.key()),
            ("emphasis", self.emphasis.key()),
        ]
    }

    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut look = Self::default();
        for (name, key) in pairs {
            match name {
                "preset" => look.preset = Preset::from_key(key).unwrap_or_default(),
                "accent" => look.accent = Accent::from_key(key).unwrap_or_default(),
                "greys" => look.greys = Greys::from_key(key).unwrap_or_default(),
                "contrast" => look.contrast = Contrast::from_key(key).unwrap_or_default(),
                "emphasis" => look.emphasis = Emphasis::from_key(key).unwrap_or_default(),
                _ => {}
            }
        }
        look
    }
}

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::Quiet => "Quiet",
            Self::Paper => "Paper",
            Self::Console => "Console",
            Self::Tiles => "Tiles",
        }
    }

    pub fn palette(self, dark: bool) -> Palette {
        let base = crate::palette(dark);
        match (self, dark) {
            (Self::Original, _) => *base,
            (Self::Quiet, false) => QUIET_LIGHT,
            (Self::Quiet, true) => QUIET_DARK,
            (Self::Paper, false) => seeded(base, PAPER[0]),
            (Self::Paper, true) => seeded(base, PAPER[1]),
            (Self::Console, false) => seeded(base, CONSOLE[0]),
            (Self::Console, true) => seeded(base, CONSOLE[1]),
            (Self::Tiles, false) => seeded(base, TILES[0]),
            (Self::Tiles, true) => seeded(base, TILES[1]),
        }
    }
}

impl Accent {
    pub fn color(self, dark: bool) -> Option<Color> {
        let [light, night] = match self {
            Self::Preset | Self::Ink => return None,
            Self::Indigo => [0x5E6AD2, 0x8B93F0],
            Self::Terracotta => [0xC2410C, 0xFB923C],
            Self::Green => [0x15803D, 0x4ADE80],
            Self::Blue => [0x2563EB, 0x3B82F6],
            Self::Purple => [0x7A4BD8, 0xB49EFA],
        };
        Some(hex(if dark { night } else { light }))
    }
}

/// Nine colours a seeded preset names: the window, a raised surface, hairlines, three text greys, the accent, its wash and the text on it.
#[derive(Clone, Copy)]
struct Seeds {
    background: u32,
    raised: u32,
    border: u32,
    foreground: u32,
    muted: u32,
    faint: u32,
    accent: u32,
    accent_soft: u32,
    on_accent: u32,
}

const fn seeds(c: [u32; 9]) -> Seeds {
    Seeds {
        background: c[0],
        raised: c[1],
        foreground: c[2],
        muted: c[3],
        faint: c[4],
        border: c[5],
        accent: c[6],
        accent_soft: c[7],
        on_accent: c[8],
    }
}

const PAPER: [Seeds; 2] = [
    seeds([
        0xFBF8F3, 0xF0E8DB, 0x2B2622, 0x72685F, 0xB3A99E, 0xE8E0D4, 0xC2410C, 0xFBE3D6, 0xFFFFFF,
    ]),
    seeds([
        0x1C1917, 0x2C2622, 0xF2EDE6, 0xA39A90, 0x6B625A, 0x2F2925, 0xFB923C, 0x3A2618, 0x1C1917,
    ]),
];
const CONSOLE: [Seeds; 2] = [
    seeds([
        0xFFFFFF, 0xF1F5F1, 0x0B0F0C, 0x5B665E, 0x9AA59D, 0xDDE3DE, 0x15803D, 0xE3F7E9, 0xFFFFFF,
    ]),
    seeds([
        0x0A0C0B, 0x141A16, 0xD7E3DA, 0x6F8274, 0x3E4A42, 0x1C2420, 0x4ADE80, 0x10291A, 0x0A0C0B,
    ]),
];
const TILES: [Seeds; 2] = [
    seeds([
        0xFFFFFF, 0xEEF2FF, 0x111827, 0x6B7280, 0x9CA3AF, 0xE5E7EB, 0x2563EB, 0xDBEAFE, 0xFFFFFF,
    ]),
    seeds([
        0x0F1115, 0x1E2533, 0xF3F4F6, 0x9CA3AF, 0x4B5563, 0x1F2937, 0x3B82F6, 0x1E3A5F, 0xFFFFFF,
    ]),
];

fn seeded(base: &Palette, seeds: Seeds) -> Palette {
    let background = hex(seeds.background);
    let raised = hex(seeds.raised);
    let surface = mix(background, raised, 0.5);
    let border = hex(seeds.border);
    let foreground = hex(seeds.foreground);
    let muted = hex(seeds.muted);
    let accent = hex(seeds.accent);
    let [r, g, b, _] = foreground;
    Palette {
        sidebar: surface,
        sidebar_foreground: foreground,
        sidebar_muted: muted,
        sidebar_raised: raised,
        sidebar_border: border,
        background,
        surface,
        surface_raised: raised,
        code: [r, g, b, base.code[3]],
        border,
        border_strong: mix(border, muted, 0.3),
        foreground,
        muted,
        faint: hex(seeds.faint),
        accent,
        accent_soft: hex(seeds.accent_soft),
        accent_foreground: foreground,
        primary: accent,
        primary_foreground: hex(seeds.on_accent),
        link: accent,
        ..*base
    }
}

pub const QUIET_LIGHT: Palette = Palette {
    sidebar: hex(0xF7F7F8),
    sidebar_foreground: hex(0x1C1C21),
    sidebar_muted: hex(0x6B6B76),
    sidebar_raised: hex(0xE9E9EE),
    sidebar_border: hex(0xE4E4E7),
    background: hex(0xFFFFFF),
    surface: hex(0xF7F7F8),
    surface_raised: hex(0xEFEFF2),
    code: wash(0x1C1C21, 0.06),
    border: hex(0xE4E4E7),
    border_strong: hex(0xD4D4D8),
    foreground: hex(0x1C1C21),
    muted: hex(0x6B6B76),
    faint: hex(0xA1A1AA),
    accent: hex(0x5E6AD2),
    accent_soft: hex(0xE8EAFB),
    accent_foreground: hex(0x1C1C21),
    primary: hex(0x5E6AD2),
    primary_foreground: hex(0xFFFFFF),
    link: hex(0x4F5BC4),
    ..LIGHT
};

pub const QUIET_DARK: Palette = Palette {
    sidebar: hex(0x151518),
    sidebar_foreground: hex(0xEDEDF0),
    sidebar_muted: hex(0x8A8A96),
    sidebar_raised: hex(0x26262D),
    sidebar_border: hex(0x26262C),
    background: hex(0x0F0F11),
    surface: hex(0x151518),
    surface_raised: hex(0x1F1F24),
    code: wash(0xEDEDF0, 0.08),
    border: hex(0x26262C),
    border_strong: hex(0x3A3A42),
    foreground: hex(0xEDEDF0),
    muted: hex(0x8A8A96),
    faint: hex(0x63636E),
    accent: hex(0x8B93F0),
    accent_soft: hex(0x2A2D4A),
    accent_foreground: hex(0xEDEDF0),
    primary: hex(0x8B93F0),
    primary_foreground: hex(0x0B0B10),
    link: hex(0x9EA5F4),
    success: hex(0x70C593),
    success_soft: hex(0x1F3328),
    warning: hex(0xEABB69),
    warning_soft: hex(0x3A311F),
    danger: hex(0xFF877C),
    danger_soft: hex(0x3F2523),
    agent: hex(0xB49EFA),
    agent_soft: hex(0x2E2840),
};

pub fn mix(from: Color, to: Color, by: f32) -> Color {
    let [r, g, b, a] = from;
    let [tr, tg, tb, _] = to;
    let step = |from: f32, to: f32| from + (to - from) * by;
    [step(r, tr), step(g, tg), step(b, tb), a]
}

fn luminance([r, g, b, _]: Color) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn tint(palette: &mut Palette, greys: Greys) {
    let toward = match greys {
        Greys::Neutral => return,
        Greys::Warm => hex(0xB07A3A),
        Greys::Cool => hex(0x3A6AB0),
    };
    for grey in [
        &mut palette.sidebar,
        &mut palette.sidebar_foreground,
        &mut palette.sidebar_muted,
        &mut palette.sidebar_raised,
        &mut palette.sidebar_border,
        &mut palette.background,
        &mut palette.surface,
        &mut palette.surface_raised,
        &mut palette.code,
        &mut palette.border,
        &mut palette.border_strong,
        &mut palette.foreground,
        &mut palette.muted,
        &mut palette.faint,
        &mut palette.accent_foreground,
    ] {
        *grey = mix(*grey, toward, 0.05);
    }
}

fn set_contrast(palette: &mut Palette, contrast: Contrast, dark: bool) {
    match contrast {
        Contrast::Standard => {}
        Contrast::Soft => {
            let page = palette.background;
            for (grey, by) in [
                (&mut palette.muted, 0.2),
                (&mut palette.sidebar_muted, 0.2),
                (&mut palette.faint, 0.2),
                (&mut palette.border, 0.3),
                (&mut palette.sidebar_border, 0.3),
                (&mut palette.border_strong, 0.2),
            ] {
                *grey = mix(*grey, page, by);
            }
            let (sidebar, surface) = (palette.sidebar, palette.surface);
            palette.sidebar_raised = mix(palette.sidebar_raised, sidebar, 0.3);
            palette.surface_raised = mix(palette.surface_raised, surface, 0.3);
        }
        Contrast::Crisp => {
            let ink = if dark { hex(0xFFFFFF) } else { hex(0x000000) };
            for text in [
                &mut palette.foreground,
                &mut palette.sidebar_foreground,
                &mut palette.accent_foreground,
            ] {
                *text = mix(*text, ink, 0.6);
            }
            let text = palette.foreground;
            for (grey, by) in [
                (&mut palette.muted, 0.3),
                (&mut palette.sidebar_muted, 0.3),
                (&mut palette.faint, 0.2),
                (&mut palette.border, 0.1),
                (&mut palette.sidebar_border, 0.1),
                (&mut palette.border_strong, 0.15),
                (&mut palette.sidebar_raised, 0.1),
                (&mut palette.surface_raised, 0.1),
            ] {
                *grey = mix(*grey, text, by);
            }
        }
    }
}

fn set_accent(palette: &mut Palette, accent: Accent, dark: bool) {
    let (color, soft, on) = match (accent, accent.color(dark)) {
        (Accent::Preset, _) => return,
        (_, Some(color)) => {
            let soft = mix(palette.background, color, if dark { 0.25 } else { 0.12 });
            let reads_dark_on_it = luminance(color) > 0.55;
            let on = if reads_dark_on_it {
                palette.background
            } else {
                hex(0xFFFFFF)
            };
            (color, soft, on)
        }
        (_, None) => (
            palette.foreground,
            palette.surface_raised,
            palette.background,
        ),
    };
    palette.accent = color;
    palette.primary = color;
    palette.link = color;
    palette.accent_soft = soft;
    palette.primary_foreground = on;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DARK;

    fn every_look() -> impl Iterator<Item = Look> {
        Preset::ALL.iter().flat_map(|&preset| {
            Accent::ALL.iter().flat_map(move |&accent| {
                Greys::ALL.iter().flat_map(move |&greys| {
                    Contrast::ALL.iter().flat_map(move |&contrast| {
                        Emphasis::ALL.iter().map(move |&emphasis| Look {
                            preset,
                            accent,
                            greys,
                            contrast,
                            emphasis,
                        })
                    })
                })
            })
        })
    }

    #[test]
    fn the_default_look_is_the_original_palette_exactly() {
        assert_eq!(Look::default().palette(false), LIGHT);
        assert_eq!(Look::default().palette(true), DARK);
        assert_eq!(Look::default().strong(), weight::STRONG);
    }

    #[test]
    fn quiet_untuned_is_the_quiet_palette() {
        let quiet = Look {
            preset: Preset::Quiet,
            ..Look::default()
        };
        assert_eq!(quiet.palette(false), QUIET_LIGHT);
        assert_eq!(quiet.palette(true), QUIET_DARK);
    }

    #[test]
    fn a_seeded_preset_takes_its_seeds_and_keeps_the_status_colours() {
        let paper = Preset::Paper.palette(false);
        assert_eq!(paper.background, hex(0xFBF8F3));
        assert_eq!(paper.primary, hex(0xC2410C));
        assert_eq!(paper.success, LIGHT.success);
        let tiles = Preset::Tiles.palette(true);
        assert_eq!(tiles.foreground, hex(0xF3F4F6));
        assert_eq!(tiles.danger, DARK.danger);
    }

    #[test]
    fn every_look_in_both_modes_stays_in_gamut() {
        let mut seen = 0;
        for look in every_look() {
            for dark in [false, true] {
                let palette = look.palette(dark);
                for (name, color) in palette.named() {
                    let in_gamut = color.iter().all(|channel| (0.0..=1.0).contains(channel));
                    assert!(in_gamut, "{look:?} {dark} {name} {color:?}");
                }
                seen += 1;
            }
        }
        assert_eq!(seen, 5 * 7 * 3 * 3 * 2 * 2);
    }

    #[test]
    fn warm_and_cool_greys_lean_the_window_toward_their_tint() {
        let warm = Look {
            greys: Greys::Warm,
            ..Look::default()
        }
        .palette(false)
        .background;
        let cool = Look {
            greys: Greys::Cool,
            ..Look::default()
        }
        .palette(false)
        .background;
        assert!(warm[0] > warm[2], "{warm:?}");
        assert!(cool[2] > cool[0], "{cool:?}");
    }

    #[test]
    fn contrast_moves_secondary_text_away_from_or_toward_the_page() {
        let distance = |contrast| {
            let palette = Look {
                contrast,
                ..Look::default()
            }
            .palette(false);
            luminance(palette.background) - luminance(palette.muted)
        };
        assert!(distance(Contrast::Soft) < distance(Contrast::Standard));
        assert!(distance(Contrast::Crisp) > distance(Contrast::Standard));
    }

    #[test]
    fn contrast_moves_raised_fills_away_from_or_toward_what_they_sit_on() {
        for dark in [false, true] {
            let distance = |contrast| {
                let palette = Look {
                    contrast,
                    ..Look::default()
                }
                .palette(dark);
                let sidebar = luminance(palette.sidebar) - luminance(palette.sidebar_raised);
                let surface = luminance(palette.surface) - luminance(palette.surface_raised);
                (sidebar.abs(), surface.abs())
            };
            let (soft, standard, crisp) = (
                distance(Contrast::Soft),
                distance(Contrast::Standard),
                distance(Contrast::Crisp),
            );
            assert!(soft.0 < standard.0 && soft.1 < standard.1, "{dark}");
            assert!(crisp.0 > standard.0 && crisp.1 > standard.1, "{dark}");
        }
    }

    #[test]
    fn an_accent_colours_what_is_chosen_and_keeps_text_legible_on_it() {
        let blue = Look {
            accent: Accent::Blue,
            ..Look::default()
        };
        let light = blue.palette(false);
        assert_eq!(light.primary, hex(0x2563EB));
        assert_eq!(light.link, hex(0x2563EB));
        assert_eq!(light.primary_foreground, hex(0xFFFFFF));
        let green_at_night = Look {
            accent: Accent::Green,
            ..Look::default()
        }
        .palette(true);
        assert_eq!(green_at_night.primary_foreground, DARK.background);
        let ink = Look {
            preset: Preset::Tiles,
            accent: Accent::Ink,
            ..Look::default()
        }
        .palette(false);
        assert_eq!(ink.primary, ink.foreground);
    }

    #[test]
    fn a_look_reads_back_from_its_pairs_and_an_unknown_key_is_the_default() {
        for look in every_look() {
            assert_eq!(Look::from_pairs(look.pairs()), look);
        }
        let odd = Look::from_pairs([("preset", "neon"), ("accent", "blue"), ("size", "big")]);
        assert_eq!(
            odd,
            Look {
                accent: Accent::Blue,
                ..Look::default()
            }
        );
    }

    #[test]
    fn regular_emphasis_draws_strong_text_at_the_regular_weight() {
        let regular = Look {
            emphasis: Emphasis::Regular,
            ..Look::default()
        };
        assert_eq!(regular.strong(), weight::REGULAR);
    }
}
