//! The product's visual system: bundled fonts, the type scale, and the one
//! palette both the native shell (through the kit's theme) and the WASM
//! views (through `view::design`) paint with.

/// Font identity. A view names a role, [`FAMILY_UI`] or [`FAMILY_MONO`], and the app alone picks
/// the face that draws it; any other family name on the wire is that family itself. No family a
/// device holds starts with a dot, so a role is never taken for one.
pub mod fonts {
    pub const FAMILY_UI: &str = ".interface";
    pub const FAMILY_MONO: &str = ".code";
    pub const EARLIER_UI: &str = "Inter";
    pub const EARLIER_MONO: &str = "JetBrains Mono";
    pub const MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
    pub const MONO_BOLD: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf");
    /// The Hangul face behind [`FAMILY_UI`]: neither Latin family draws
    /// 한글, so every Korean run falls back, and the fallback is named
    /// rather than searched (`app/src/shell.rs`'s chains).
    pub const FAMILY_UI_HANGUL: &str = "Pretendard";
    pub const UI_HANGUL_REGULAR: &[u8] = include_bytes!("../assets/fonts/Pretendard-Regular.otf");
    pub const UI_HANGUL_BOLD: &[u8] = include_bytes!("../assets/fonts/Pretendard-Bold.otf");
    /// The Hangul face behind [`FAMILY_MONO`]. A code face exists for its
    /// column grid, and [`FAMILY_UI_HANGUL`] is proportional — Korean in a
    /// terminal or a diff has to land on a monospaced Hangul face.
    pub const FAMILY_MONO_HANGUL: &str = "D2Coding";
    /// This crate's own files, two Latin families and a Hangul one behind each, each the vendor's
    /// own released static face (see `assets/fonts/SOURCES`). The app
    /// bundles its own set instead (`crates/host/src/fonts.rs`
    /// `BUNDLED_FACES`); nothing it draws comes from here. The emoji face
    /// supplies fallback glyphs; it is not a separate product type role.
    ///
    /// ONE FILE PER FACE, and no variable font: the shell's text system
    /// shapes with the matched face's own weight and rasterizes with no
    /// variation settings, so a family holding one variable face draws every
    /// weight at 400 and slants for nothing. Hangul has no italic in any
    /// open font: an italic run slants its Latin and stays upright in 한글.
    pub const ASSETS: [&str; 13] = [
        "assets/fonts/Inter-Regular.ttf",
        "assets/fonts/Inter-Bold.ttf",
        "assets/fonts/Inter-Italic.ttf",
        "assets/fonts/Inter-BoldItalic.ttf",
        "assets/fonts/JetBrainsMono-Regular.ttf",
        "assets/fonts/JetBrainsMono-Bold.ttf",
        "assets/fonts/JetBrainsMono-Italic.ttf",
        "assets/fonts/JetBrainsMono-BoldItalic.ttf",
        "assets/fonts/Pretendard-Regular.otf",
        "assets/fonts/Pretendard-Bold.otf",
        "assets/fonts/D2Coding-Regular.ttf",
        "assets/fonts/D2Coding-Bold.ttf",
        "assets/fonts/NotoColorEmoji.ttf",
    ];
}

/// Text sizes, in pixels. Whatever is written on a screen, the app's own or a view's, is set at one
/// of these steps: a screen names the step by what the words are and never writes a number. Two
/// neighbours differ enough to be told apart at a glance, so what a size does not say is said by
/// weight and colour: a section's head is the body in medium, a time is [`Step::Secondary`] muted.
///
/// A computer has four sizes, since most of its screen is body text and a title there stands close
/// to what it names; a phone, read from further away and opening each place by a large title, has
/// five.
pub mod type_scale {
    /// What some words are, which gives them their size.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Step {
        /// the name a place opens with, a figure or a code that stands alone
        Large,
        /// the name of the one thing a page is about
        Heading,
        /// a page's title in its title row, the title of a dialog
        Title,
        /// what is read and written, and the head of a section in it
        Body,
        /// what stands beside the body: a caption, a time, a count, a badge, code
        Secondary,
    }

    /// What the height of a line is to its size where nothing says it: gpui's own.
    pub const HOSTS_LINE: f64 = 1.618_034;

    /// A step's size and the height of its lines; none is the host's own line height.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Set {
        pub size: f64,
        pub line: Option<f64>,
    }

    impl Set {
        /// How tall one of its lines stands.
        pub fn tall(self) -> f64 {
            self.line.unwrap_or(self.size * HOSTS_LINE)
        }

        /// As large as the text size somebody chose makes it.
        pub fn times(self, by: f64) -> Self {
            Self {
                size: self.size * by,
                line: self.line.map(|line| line * by),
            }
        }
    }

    const fn lined(size: f64, line: f64) -> Set {
        Set {
            size,
            line: Some(line),
        }
    }

    const fn on_the_hosts_line(size: f64) -> Set {
        Set { size, line: None }
    }

    impl Step {
        pub const ALL: [Self; 5] = [
            Self::Large,
            Self::Heading,
            Self::Title,
            Self::Body,
            Self::Secondary,
        ];

        /// On a computer, under a pointer.
        pub const fn pointer(self) -> Set {
            match self {
                Self::Large => lined(22., 28.),
                Self::Heading | Self::Title => lined(16., 22.),
                Self::Body => on_the_hosts_line(13.),
                Self::Secondary => on_the_hosts_line(12.),
            }
        }

        /// On a phone, under a finger.
        pub const fn touch(self) -> Set {
            match self {
                Self::Large => lined(34., 41.),
                Self::Heading => lined(22., 28.),
                Self::Title => lined(17., 22.),
                Self::Body => lined(15., 21.),
                Self::Secondary => lined(13., 18.),
            }
        }
    }

    /// Size and line as one value for CSS `font`, e.g. `font: 500 var(--type-body) system-ui`.
    pub fn css(touch: bool) -> String {
        use std::fmt::Write as _;

        let mut css = String::from(":root{");
        for step in Step::ALL {
            let name = match step {
                Step::Large => "large",
                Step::Heading => "heading",
                Step::Title => "title",
                Step::Body => "body",
                Step::Secondary => "secondary",
            };
            let set = if touch { step.touch() } else { step.pointer() };
            let line = match set.line {
                Some(px) => format!("{px}px"),
                None => HOSTS_LINE.to_string(),
            };
            write!(css, "--type-{name}:{}px/{line};", set.size).unwrap();
        }
        css.push('}');
        css
    }

    /// A standalone page has no host to tell it which hand is reading.
    pub fn browser_css() -> String {
        format!("{}@media(pointer:coarse){{{}}}", css(false), css(true))
    }
}

mod face;
pub mod names;
pub mod wanted;
pub use face::{Pattern, ink, pattern};
pub use names::Network;

pub mod look;
pub use look::Look;

pub use ::sentence::kit as sentence;
pub use ::sentence::{as_is, say, sentences};
mod found_by_link;
pub use found_by_link::agreed_to_with_a_short_link;
mod powers;
pub use powers::powers;
mod words;
pub use words::{badge, kind, named, note, runner_badge, runs_itself};

pub mod weight {
    pub const REGULAR: f64 = 400.;
    pub const MEDIUM: f64 = 500.;
    pub const STRONG: f64 = 500.;
}

pub const ROOT: f64 = type_scale::Step::Body.pointer().size;

/// Where a layout changes shape, in the view's pixels of the body it is laid
/// out in (the window's logical px over the reader's zoom): below [`COMPACT_BELOW`] one pane at a time (a phone, 360-430),
/// from [`WIDE_FROM`] every pane docks (explorer's stack point today);
/// between them the view's own `docks` arithmetic decides. 480 is above the
/// widest phone. [`PHONE`] is the narrowest a pane beside its list is read in:
/// where the two do not fit, each is a page of its own (`design::one_page`).
pub mod width {
    pub const PHONE: f64 = 320.;
    pub const COMPACT_BELOW: f64 = 480.;
    pub const WIDE_FROM: f64 = 960.;
    pub const NUMBER: f64 = 64.;
    pub const LABEL: f64 = 120.;
    pub const COLUMN: f64 = 140.;
    pub const SIDE: f64 = 300.;
    pub const DETAIL: f64 = 460.;
}

/// Corner radii, in pixels. The shell's canvas is square: a control, a
/// card and a modal have corners, and only an avatar or a dot is a circle.
pub mod radius {
    /// a control: a button, an input, a list row
    pub const CONTROL: f64 = 0.;
    /// a card, a panel, a modal
    pub const CARD: f64 = 0.;
    /// a pill: an avatar
    pub const PILL: f64 = 999.;
}

pub mod focus_mark {
    pub const FIELD: f64 = 1.;
    pub const CONTROL_RING: f64 = 2.;
}

/// Gaps and insets, in pixels. One ladder: every gap the kit's builders open
/// and every edge they pad is a step on it, so a view names the step instead
/// of the number. The Expo app's `gap` is this ladder, step for step (mobile
/// `src/design/tokens.gen.ts:94-103` `spacing`), so a touch layout names the
/// same steps.
pub mod spacing {
    /// two lines that read as one: a name over its caption
    pub const HAIR: f64 = 2.;
    /// the tightest gap: a row's own inset, two lines that belong together
    pub const XXS: f64 = 4.;
    /// a label over the thing it names: a field, a stacked key/value
    pub const XS: f64 = 6.;
    /// the default gap between siblings in a row or a column
    pub const SM: f64 = 8.;
    /// a gap that separates without opening a section
    pub const MD: f64 = 10.;
    /// a card's inset, and the gap between a label and its value
    pub const LG: f64 = 12.;
    /// between blocks of one page: wider than a card's inset, short of a section
    pub const BLOCK: f64 = 16.;
    /// a section inset: what an empty state or a centred block sits in
    pub const XL: f64 = 24.;
}

/// The heights a view fixes, in pixels, so rows line up across views and a
/// list can be reserved or virtualized without measuring text.
pub mod height {
    /// a list row: a chat name, a file, a forge item
    pub const ROW: f64 = 26.;
    /// a control on one line: a toolbar button, a picker, an input beside one
    pub const CONTROL: f64 = 28.;
    /// a person's initial inline with small text: a byline, a reply line
    pub const AVATAR_SM: f64 = 18.;
    /// a person's initial in a list row: a member, a dm
    pub const AVATAR: f64 = 20.;
    /// a person's initial heading a card or panel
    pub const AVATAR_LG: f64 = 24.;
    /// the smallest box a pointer presses, each way (the AX door's AX-017)
    pub const HIT: f64 = 24.;

    /// an icon on an icon button or in a title row: the desktop shell's own
    /// (the app's chrome draws its bell and settings icons at 16)
    pub const ICON: f64 = 16.;

    /// The heights under a finger (`window.touch()`): Apple's 44pt, Android's
    /// 48dp. Each number is mobile `src/design/theme.ts` `size`
    /// (`theme.ts:69-88`) at the line named on it; an avatar's initial is
    /// the Expo kit's `Avatar` table (`src/kit/Avatar.tsx:7` `TEXT`).
    pub mod touch {
        /// a page's title row (`theme.ts:70` `header`)
        pub const HEADER: f64 = 56.;
        /// a list row (`theme.ts:72` `row`)
        pub const ROW: f64 = 48.;
        /// a list row with a caption under its title (`theme.ts:73`
        /// `rowTall`)
        pub const ROW_TALL: f64 = 56.;
        /// a control on one line (`theme.ts:74` `control`)
        pub const CONTROL: f64 = 44.;
        /// a small button (`theme.ts:76` `small`)
        pub const SMALL: f64 = 36.;
        /// the smallest box a finger presses, each way (`theme.ts:71` `hit`)
        pub const HIT: f64 = 44.;
        /// a few choices in one box, its two hairlines included
        /// (`theme.ts:77` `segmented`)
        pub const SEGMENTED: f64 = 36.;
        /// a state word on a tag (`theme.ts:79` `badge`)
        pub const BADGE: f64 = 20.;
        /// a row of a sheet (`theme.ts:80` `sheetRow`)
        pub const SHEET_ROW: f64 = 52.;
        /// a bar of tabs, its hairline included (`theme.ts:81` `strip`)
        pub const STRIP: f64 = 44.;
        /// a person's initial in a list row or beside a message
        /// (`theme.ts:86` `avatar.list`)
        pub const AVATAR: f64 = 32.;
        /// [`AVATAR`]'s initial (the Expo kit's `Avatar` sizes its
        /// initials by a table, not one ratio)
        pub const AVATAR_TEXT: f64 = 13.;
        /// a person's initial inline: a title row, a mention (`theme.ts:86`
        /// `avatar.inline`)
        pub const AVATAR_INLINE: f64 = 24.;
        /// [`AVATAR_INLINE`]'s initial
        pub const AVATAR_INLINE_TEXT: f64 = 11.;
        /// a person's initial heading a sheet (`theme.ts:86` `avatar.sheet`)
        pub const AVATAR_SHEET: f64 = 40.;
        /// [`AVATAR_SHEET`]'s initial
        pub const AVATAR_SHEET_TEXT: f64 = 16.;
        /// a person's initial heading their own page (`theme.ts:86`
        /// `avatar.detail`)
        pub const AVATAR_DETAIL: f64 = 56.;
        /// [`AVATAR_DETAIL`]'s initial
        pub const AVATAR_DETAIL_TEXT: f64 = 22.;
        /// an icon on an icon button or in a title row (`theme.ts:87`
        /// `icon.hit`)
        pub const ICON: f64 = 22.;
        /// an icon leading a list row (`theme.ts:87` `icon.row`)
        pub const ICON_ROW: f64 = 18.;
        /// an icon leading a sheet row (`theme.ts:87` `icon.sheet`)
        pub const ICON_SHEET: f64 = 20.;
        /// an empty state's icon (`theme.ts:87` `icon.empty`)
        pub const ICON_EMPTY: f64 = 28.;
    }
}

/// One sRGB color as the wire carries it: `[r, g, b, a]` in `0.0..=1.0`.
pub type Color = [f32; 4];

/// The named colors of one appearance, the shell's calm set: warm-neutral
/// greys, a sidebar one step off the window (not ink), ink itself as the
/// accent for what is chosen, and the four status tones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// the sidebar rail: one step off the window, like any surface
    pub sidebar: Color,
    /// text on the sidebar
    pub sidebar_foreground: Color,
    /// secondary text on the sidebar: section names, the resting rows
    pub sidebar_muted: Color,
    /// the chosen or hovered sidebar row
    pub sidebar_raised: Color,
    /// hairlines on the sidebar
    pub sidebar_border: Color,
    /// the window
    pub background: Color,
    /// a sidebar, a pane, a card — one step off the window
    pub surface: Color,
    /// a raised surface: a hovered row, a code block
    pub surface_raised: Color,
    pub code: Color,
    /// hairlines between regions
    pub border: Color,
    /// the border of a button; a field's is `faint`
    pub border_strong: Color,
    /// body text
    pub foreground: Color,
    /// secondary text
    pub muted: Color,
    /// the quietest colour still seen, 3:1 on every ground: the edge of what a person fills in or
    /// ticks, what is disabled and a mark beside words; words to be read are `muted`
    pub faint: Color,
    /// the accent itself: the live dot, the focus ring, the selection bar
    pub accent: Color,
    /// the accent as a wash behind a chosen row
    pub accent_soft: Color,
    /// text on the accent wash
    pub accent_foreground: Color,
    /// a primary action's fill (the indigo) and its text
    pub primary: Color,
    pub primary_foreground: Color,
    pub link: Color,
    pub success: Color,
    pub success_soft: Color,
    pub warning: Color,
    pub warning_soft: Color,
    pub danger: Color,
    pub danger_soft: Color,
    pub highlight: Color,
    pub highlight_soft: Color,
}

/// The tile of a program whose view's manifest names `tint`: its ground and the ink on it. A tint
/// the palette has a tone for takes that tone; an unknown one, or none, is the neutral tile.
pub fn tile(tint: &str, dark: bool, palette: &Palette) -> [Color; 2] {
    let hued = |light: [u32; 2], in_the_dark: [u32; 2]| match dark {
        true => in_the_dark.map(hex),
        false => light.map(hex),
    };
    match tint {
        "blue" => hued([0xD8EDFF, 0x1762B6], [0x182E4B, 0x99CEFF]),
        "teal" => hued([0xCBF6EF, 0x00786C], [0x003732, 0x6AE2D4]),
        "green" => [palette.success_soft, palette.success],
        "lime" => hued([0xE4F1D1, 0x546E0D], [0x27330E, 0xBAD787]),
        "amber" => hued([0xFDEFBA, 0x8D6C00], [0x3B2F04, 0xF2D76C]),
        "orange" => hued([0xFFE3D1, 0xA34100], [0x45240F, 0xFFB589]),
        "red" => [palette.danger_soft, palette.danger],
        "pink" => hued([0xFFE0EF, 0x9E366F], [0x442032, 0xFFADD5]),
        "violet" => hued([0xF0EAFC, 0x7A4BD8], [0x353241, 0xB49EFA]),
        _ => [palette.surface_raised, palette.foreground],
    }
}

const fn hex(value: u32) -> Color {
    [
        ((value >> 16) & 0xff) as f32 / 255.,
        ((value >> 8) & 0xff) as f32 / 255.,
        (value & 0xff) as f32 / 255.,
        1.,
    ]
}

const fn wash(value: u32, alpha: f32) -> Color {
    let [r, g, b, _] = hex(value);
    [r, g, b, alpha]
}

/// The twelve drawing inks a whiteboard offers (tldraw's set), light and dark: black, grey,
/// violet, red, green, yellow, light violet, blue, light blue, orange, light green, light red.
pub mod ink {
    use super::{Color, hex};
    /// Stroke width and type size at sizes S, M, L and XL, in points at full zoom (tldraw's).
    pub const STROKE: [f64; 4] = [2., 3.5, 5., 10.];
    pub const TEXT: [f64; 4] = [18., 24., 36., 44.];
    pub const LIGHT: [Color; 12] = [
        hex(0x1D1D1D),
        hex(0x9FA8B2),
        hex(0xAE3EC9),
        hex(0xE03131),
        hex(0x099268),
        hex(0xF1AC4B),
        hex(0xE085F4),
        hex(0x4465E9),
        hex(0x4BA1F1),
        hex(0xE16919),
        hex(0x4CB05E),
        hex(0xF87777),
    ];
    pub const DARK: [Color; 12] = [
        hex(0xF2F2F2),
        hex(0x9398B0),
        hex(0x9D4EDD),
        hex(0xE03131),
        hex(0x099268),
        hex(0xFFC034),
        hex(0xC77CFF),
        hex(0x4F72FC),
        hex(0x4DABF7),
        hex(0xF76707),
        hex(0x40C057),
        hex(0xFF8787),
    ];
}

pub const LIGHT: Palette = Palette {
    sidebar: hex(0xF5F5F3),
    sidebar_foreground: hex(0x111111),
    sidebar_muted: hex(0x6B6B6B),
    sidebar_raised: hex(0xEFEFED),
    sidebar_border: hex(0xE6E6E6),
    background: hex(0xFFFFFF),
    surface: hex(0xF5F5F3),
    surface_raised: hex(0xEFEFED),
    code: wash(0x111111, 0.08),
    border: hex(0xE6E6E6),
    border_strong: hex(0xCFCFCF),
    foreground: hex(0x111111),
    muted: hex(0x6B6B6B),
    faint: hex(0x888888),
    accent: hex(0x111111),
    accent_soft: hex(0xEFEFED),
    accent_foreground: hex(0x111111),
    primary: hex(0x111111),
    primary_foreground: hex(0xFFFFFF),
    link: hex(0x111111),
    success: hex(0x2E7C32),
    success_soft: hex(0xE6F2E7),
    warning: hex(0x995F0D),
    warning_soft: hex(0xFBF0DA),
    danger: hex(0xB42318),
    danger_soft: hex(0xFCE8E6),
    highlight: hex(0x285BF5),
    highlight_soft: hex(0xE5ECFF),
};

pub const DARK: Palette = Palette {
    sidebar: hex(0x2D2D2D),
    sidebar_foreground: hex(0xD5D5D5),
    sidebar_muted: hex(0x9D9D9D),
    sidebar_raised: hex(0x333333),
    sidebar_border: hex(0x3A3A3A),
    background: hex(0x262626),
    surface: hex(0x2D2D2D),
    surface_raised: hex(0x333333),
    code: wash(0xD5D5D5, 0.12),
    border: hex(0x3A3A3A),
    border_strong: hex(0x494949),
    foreground: hex(0xD5D5D5),
    muted: hex(0x9D9D9D),
    faint: hex(0x868686),
    accent: hex(0xD5D5D5),
    accent_soft: hex(0x333333),
    accent_foreground: hex(0xD5D5D5),
    primary: hex(0xD5D5D5),
    primary_foreground: hex(0x262626),
    link: hex(0xD5D5D5),
    success: hex(0x70C593),
    success_soft: hex(0x2A372F),
    warning: hex(0xEABB69),
    warning_soft: hex(0x3A3327),
    danger: hex(0xFF877C),
    danger_soft: hex(0x432F2E),
    highlight: hex(0x86A4FF),
    highlight_soft: hex(0x323540),
};

macro_rules! crosses_as {
    ($field:ident) => {
        stringify!($field)
    };
    ($field:ident $name:literal) => {
        $name
    };
}

macro_rules! named_colours {
    ($($field:ident $(as $name:literal)?),* $(,)?) => {
        impl Palette {
            pub fn named(&self) -> Vec<(&'static str, Color)> {
                vec![$((crosses_as!($field $($name)?), self.$field)),*]
            }
            pub fn set(&mut self, name: &str, color: Color) -> bool {
                match name {
                    $(crosses_as!($field $($name)?) => {
                        self.$field = color;
                        true
                    })*
                    _ => false,
                }
            }
        }
    };
}

named_colours!(
    sidebar,
    sidebar_foreground,
    sidebar_muted,
    sidebar_raised,
    sidebar_border,
    background,
    surface,
    surface_raised,
    code,
    border,
    border_strong,
    foreground,
    muted,
    faint,
    accent,
    accent_soft,
    accent_foreground,
    primary,
    primary_foreground,
    link,
    success,
    success_soft,
    warning,
    warning_soft,
    danger,
    danger_soft,
    highlight as "agent",
    highlight_soft as "agent_soft",
);

/// The palette of an appearance.
pub const fn palette(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

/// `#rrggbb` (or `#rrggbbaa` when translucent) — the notation the kit's
/// theme JSON and SVG both read.
pub fn css(color: Color) -> String {
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    let [r, g, b, a] = color;
    if a >= 1. {
        format!("#{:02x}{:02x}{:02x}", channel(r), channel(g), channel(b))
    } else {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            channel(r),
            channel(g),
            channel(b),
            channel(a)
        )
    }
}

/// The same palette as a gpui-kit theme set: two themes, one per mode, so
/// the kit's own controls (buttons, inputs, checkboxes, scrollbars) paint
/// with the colors the views paint with.
pub fn kit_theme_json(light: (&str, &Palette), dark: (&str, &Palette)) -> String {
    let theme = |name: &str, mode: &str, p: &Palette| {
        let c = css;
        format!(
            r##"{{
  "name": "{name}",
  "mode": "{mode}",
  "font.family": "{ui}",
  "font.size": {body},
  "mono_font.family": "{mono}",
  "mono_font.size": {mono_size},
  "radius": {radius},
  "radius.lg": {radius_lg},
  "shadow": false,
  "colors": {{
    "background": "{bg}",
    "foreground": "{fg}",
    "border": "{border}",
    "input.border": "{border_strong}",
    "ring": "{accent}",
    "caret": "{fg}",
    "selection.background": "{selection}",
    "muted.background": "{surface}",
    "muted.foreground": "{muted}",
    "accent.background": "{surface_raised}",
    "accent.foreground": "{fg}",
    "secondary.background": "{surface}",
    "secondary.hover.background": "{surface_raised}",
    "secondary.active.background": "{accent_soft}",
    "secondary.foreground": "{fg}",
    "primary.background": "{primary}",
    "primary.hover.background": "{primary}",
    "primary.active.background": "{primary}",
    "primary.foreground": "{primary_fg}",
    "danger.background": "{danger}",
    "danger.foreground": "{bg}",
    "success.background": "{success}",
    "success.foreground": "{bg}",
    "warning.background": "{warning}",
    "warning.foreground": "{bg}",
    "info.background": "{link}",
    "info.foreground": "{bg}",
    "link.foreground": "{link}",
    "link.hover.foreground": "{link}",
    "link.active.foreground": "{link}",
    "popover.background": "{bg}",
    "popover.foreground": "{fg}",
    "list.background": "{bg}",
    "list.hover.background": "{surface}",
    "list.active.background": "{accent_soft}",
    "list.active.border": "{accent}",
    "list.even.background": "{bg}",
    "list.head.background": "{surface}",
    "table.background": "{bg}",
    "table.hover.background": "{surface}",
    "table.active.background": "{accent_soft}",
    "table.active.border": "{accent}",
    "table.even.background": "{bg}",
    "table.head.background": "{surface}",
    "table.head.foreground": "{muted}",
    "table.row.border": "{border}",
    "sidebar.background": "{sidebar}",
    "sidebar.foreground": "{sidebar_fg}",
    "sidebar.border": "{sidebar_border}",
    "sidebar.accent.background": "{sidebar_raised}",
    "sidebar.accent.foreground": "{sidebar_fg}",
    "sidebar.primary.background": "{accent}",
    "sidebar.primary.foreground": "{primary_fg}",
    "tab_bar.background": "{surface}",
    "tab_bar.segmented.background": "{surface}",
    "tab.background": "{surface}",
    "tab.foreground": "{muted}",
    "tab.active.background": "{bg}",
    "tab.active.foreground": "{fg}",
    "group_box.background": "{surface}",
    "group_box.foreground": "{fg}",
    "description_list_label.background": "{surface}",
    "description_list_label.foreground": "{muted}",
    "switch.background": "{border_strong}",
    "slider.bar.background": "{accent}",
    "slider.thumb.background": "{bg}",
    "progress_bar.background": "{accent}",
    "skeleton.background": "{surface_raised}",
    "scrollbar.background": "{bg}00",
    "scrollbar.thumb.background": "{border_strong}",
    "scrollbar.thumb.hover.background": "{muted}",
    "drag_border": "{accent}",
    "drop_target.background": "{accent_soft}",
    "title_bar.background": "{bg}",
    "title_bar.border": "{border}",
    "window.border": "{border}"
  }}
}}"##,
            ui = fonts::FAMILY_UI,
            mono = fonts::FAMILY_MONO,
            body = type_scale::Step::Body.pointer().size,
            mono_size = type_scale::Step::Secondary.pointer().size,
            radius = radius::CONTROL as usize,
            radius_lg = radius::CARD as usize,
            sidebar = c(p.sidebar),
            sidebar_fg = c(p.sidebar_foreground),
            sidebar_border = c(p.sidebar_border),
            sidebar_raised = c(p.sidebar_raised),
            bg = c(p.background),
            fg = c(p.foreground),
            border = c(p.border),
            border_strong = c(p.border_strong),
            accent = c(p.accent),
            selection = c([p.accent[0], p.accent[1], p.accent[2], 0.28]),
            surface = c(p.surface),
            surface_raised = c(p.surface_raised),
            muted = c(p.muted),
            accent_soft = c(p.accent_soft),
            primary = c(p.primary),
            primary_fg = c(p.primary_foreground),
            danger = c(p.danger),
            success = c(p.success),
            warning = c(p.warning),
            link = c(p.link),
        )
    };
    format!(
        "{{\"name\": \"Ducktape\", \"themes\": [{}, {}]}}",
        theme(light.0, "light", light.1),
        theme(dark.0, "dark", dark.1)
    )
}

/// The theme names `kit_theme_json` registers.
pub const LIGHT_THEME: &str = "Ducktape Light";
pub const DARK_THEME: &str = "Ducktape Dark";

/// A key or hash as every view shows it: the first 8 and last 4 characters
/// (`9f3a1b2c…c21e`). A text short enough that cutting would not shorten it
/// stays whole. Cuts on character boundaries.
pub fn short_hex(text: &str) -> String {
    const HEAD: usize = 8;
    const TAIL: usize = 4;
    let count = text.chars().count();
    if count <= HEAD + TAIL + 1 {
        return text.to_owned();
    }
    let head: String = text.chars().take(HEAD).collect();
    let tail: String = text.chars().skip(count - TAIL).collect();
    format!("{head}…{tail}")
}

/// A key's fingerprint, to compare by eye with the device that shows it:
/// the first four bytes of its SHA-256 in upper-case hex, split in two
/// (`4354 C7BD`). It is the app's `noded-client` `join::fingerprint`
/// (`crates/noded-client/src/join.rs:51-58`), which the Expo app calls
/// (`app/settings.tsx:63`, `app/account/index.tsx:148`).
pub fn fingerprint(key: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let hex: String = Sha256::digest(key)[..4]
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect();
    format!("{} {}", &hex[..4], &hex[4..])
}

pub use abi::unhex;

// Bytes as a person reads them: a key or hash up to 32 bytes as `short_hex`,
// else their count and the head and tail `short_hex` keeps, without hexing
// the whole payload.
pub fn preview(bytes: &[u8]) -> String {
    match bytes.len() {
        0 => "0 bytes".into(),
        1..=32 => short_hex(&abi::hex(bytes)),
        len => format!(
            "{len} bytes · {}",
            short_hex(&(abi::hex(&bytes[..8]) + &abi::hex(&bytes[len - 2..])))
        ),
    }
}

/// A program's id without its owner, `harness` of `ducktape-industries/harness`: what a screen has
/// room for, and what tells one owner's programs apart.
pub fn program_name(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbouring_sizes_are_told_apart_and_no_screen_has_more_than_five() {
        use type_scale::Step;
        for (sizes, count) in [
            (Step::ALL.map(|step| step.pointer().size), 4),
            (Step::ALL.map(|step| step.touch().size), 5),
        ] {
            let mut own = sizes.to_vec();
            own.dedup();
            assert_eq!(own.len(), count, "{sizes:?}");
            assert!(
                own.windows(2).all(|pair| pair[0] - pair[1] >= 1.),
                "{own:?}"
            );
        }
    }

    #[test]
    fn inline_code_stands_off_every_ground_it_lies_on() {
        let over = |[r, g, b, a]: Color, [gr, gg, gb, _]: Color| {
            css([
                r * a + gr * (1. - a),
                g * a + gg * (1. - a),
                b * a + gb * (1. - a),
                1.,
            ])
        };
        for p in [&LIGHT, &DARK] {
            for ground in [p.background, p.surface, p.surface_raised, p.accent_soft] {
                assert_ne!(over(p.code, ground), css(ground), "{:?}", css(ground));
            }
        }
    }

    #[test]
    fn short_hex_keeps_head_and_tail() {
        assert_eq!(short_hex(&"ab".repeat(32)), "abababab…abab");
        assert_eq!(short_hex("0123456789abc"), "0123456789abc");
        assert_eq!(short_hex("0123456789abcd"), "01234567…abcd");
        assert_eq!(short_hex(""), "");
        assert_eq!(
            short_hex("오리테이프오리테이프오리테이프"),
            "오리테이프오리테…리테이프"
        );
    }
    #[test]
    fn unhex_reads_hex_back() {
        for bytes in [&[][..], &[0], &[0xab, 0x01, 0xff]] {
            assert_eq!(unhex(&abi::hex(bytes)).as_deref(), Some(bytes));
        }
        assert_eq!(unhex("ABff"), Some(vec![0xab, 0xff]));
        for bad in ["a", "zz", "é1", "0x00"] {
            assert_eq!(unhex(bad), None, "{bad}");
        }
    }
    #[test]
    fn a_preview_keeps_a_short_run_and_counts_a_long_one() {
        assert_eq!(preview(&[]), "0 bytes");
        assert_eq!(preview(&[0xab; 4]), "abababab");
        assert_eq!(preview(&[0xab; 32]), "abababab…abab");
        let mut long = vec![0x11; 40];
        long[39] = 0x22;
        assert_eq!(preview(&long), "40 bytes · 11111111…1122");
    }
    #[test]
    fn an_agent_wears_its_manager_and_a_held_one_its_standing() {
        use identity_role::{Category, Kind, Standing};
        let agent = |standing| Kind::Program {
            manager: 7,
            category: Category::Agent,
            standing,
            script: None,
        };
        let named = |number: u64| Some(format!("#{number}"));
        let active = agent(Standing::Active);
        assert_eq!(
            badge(&active, named).as_deref(),
            Some("Agent · managed by #7")
        );
        assert_eq!(
            badge(&Kind::System("chat".into()), named).as_deref(),
            Some("Program · chat")
        );
        assert_eq!(badge(&Kind::User, named), None);
        for (category, says) in [
            (Category::Resource, "Resource · managed by #7"),
            (Category::Computer, "Computer · managed by #7"),
        ] {
            let no_agent = Kind::Program {
                manager: 7,
                category,
                standing: Standing::Active,
                script: None,
            };
            assert_eq!(badge(&no_agent, named).as_deref(), Some(says));
            assert_eq!(runner_badge(&no_agent, named).as_deref(), Some(says));
        }
        assert_eq!(note(&active), None);
        assert_eq!(note(&agent(Standing::Suspended)), Some("suspended"));
        assert_eq!(note(&agent(Standing::Revoked)), Some("revoked"));
        assert_eq!(note(&Kind::User), None);
    }
    #[test]
    fn an_agent_whose_own_machine_runs_it_says_so() {
        use identity_role::{Category, Kind, Script, Standing};
        let agent = |script| Kind::Program {
            manager: 7,
            category: Category::Agent,
            standing: Standing::Active,
            script,
        };
        let harness = agent(Some(Script {
            calls: "ducktape-industries/harness".into(),
            config: "/home/maya/agents/scout.md".into(),
        }));
        let named = |number: u64| Some(format!("#{number}"));
        assert_eq!(
            kind(&harness, |_| None),
            "Agent",
            "a manager not read yet is not named by a number first"
        );
        assert_eq!(runs_itself(&harness), None);
        assert_eq!(runs_itself(&agent(None)), Some("external"));
        assert_eq!(runs_itself(&Kind::User), None);
        assert_eq!(runs_itself(&Kind::System("chat".into())), None);
        assert_eq!(
            runner_badge(&harness, named).as_deref(),
            Some("Agent · managed by #7"),
            "one that runs here is an agent, with no name of a program beside it"
        );
        assert_eq!(
            runner_badge(&agent(None), named).as_deref(),
            Some("Agent · external · managed by #7")
        );
        assert_eq!(
            runner_badge(&Kind::System("chat".into()), named).as_deref(),
            Some("Program · chat")
        );
        assert_eq!(runner_badge(&Kind::User, named), None);
        assert_eq!(
            badge(&harness, named).as_deref(),
            Some("Agent · managed by #7")
        );
    }
    #[test]
    fn a_fingerprint_is_the_first_four_bytes_of_the_keys_sha256() {
        assert_eq!(fingerprint(&[0; 32]), "6668 7AAD");
    }
    #[test]
    fn every_embedded_font_file_exists_and_is_truetype() {
        for asset in fonts::ASSETS {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(asset);
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|error| panic!("font asset {asset} unreadable: {error}"));
            let magic = &bytes[..4];
            assert!(
                magic == b"\x00\x01\x00\x00" || magic == b"OTTO" || magic == b"true",
                "{asset} is not a TrueType/OpenType file"
            );
        }
    }

    #[test]
    fn every_colour_crosses_by_its_name() {
        let mut palette = DARK;
        for (name, color) in LIGHT.named() {
            assert!(palette.set(name, color), "{name}");
        }
        assert_eq!(palette, LIGHT);
        assert!(!palette.set("glow", [1.; 4]));
    }

    #[test]
    fn the_highlight_crosses_by_the_name_every_view_has_read_it_by() {
        let named = LIGHT.named();
        let of = |name: &str| named.iter().find(|(own, _)| *own == name).map(|own| own.1);
        assert_eq!(of("agent"), Some(LIGHT.highlight));
        assert_eq!(of("agent_soft"), Some(LIGHT.highlight_soft));
        assert_eq!((of("highlight"), of("highlight_soft")), (None, None));
    }

    #[test]
    fn a_tile_is_violet_whatever_the_highlight_is() {
        for dark in [false, true] {
            let tiles = look::Highlight::ALL.iter().map(|&highlight| {
                let look = Look {
                    highlight,
                    ..Look::default()
                };
                tile("violet", dark, &look.palette(dark))
            });
            let tiles: Vec<_> = tiles.collect();
            assert!(tiles.iter().all(|own| own == &tiles[0]), "{tiles:?}");
        }
    }

    #[test]
    fn css_notation_round_trips_the_palette() {
        assert_eq!(css(hex(0x5B5FC7)), "#5b5fc7");
        assert_eq!(css([1., 1., 1., 0.5]), "#ffffff80");
    }

    #[test]
    fn the_kit_theme_json_names_both_modes_and_the_product_fonts() {
        let json = kit_theme_json((LIGHT_THEME, &LIGHT), (DARK_THEME, &DARK));
        assert!(json.contains("\"Ducktape Light\""));
        assert!(json.contains("\"Ducktape Dark\""));
        assert!(json.contains("\"font.family\": \".interface\""));
        assert!(json.contains("\"mode\": \"dark\""));
        let braces = json.matches('{').count();
        assert_eq!(braces, json.matches('}').count());
    }
}

sentences!();
