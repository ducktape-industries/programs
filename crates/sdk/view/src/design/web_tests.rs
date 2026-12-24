//! The kit's tokens as CSS custom properties (`web/kit-tokens.css`), generated from the palettes
//! and ladders so an HTML artboard draws with the numbers a view draws with.
use super::{Face, Ladder, POINTER, ROOT, TOUCH, Type};
use crate::Rems;
use ::design::{DARK, LIGHT, Palette, css, height, radius, spacing, type_scale, weight, width};

const COMMITTED: &str = include_str!("../../web/kit-tokens.css");

const REGENERATE: &str = "KIT_TOKENS=write cargo test -p view --lib design::web_tests";

fn number(value: f64) -> String {
    let rounded = (value * 100.).round() / 100.;
    format!("{rounded}")
}

fn length(rems: Rems) -> String {
    format!("{}px", number(f64::from(rems.0) * ROOT))
}

fn pixels(value: f64) -> String {
    format!("{}px", number(value))
}

macro_rules! colors {
    ($palette:expr; $($field:ident),* $(,)?) => {{
        let Palette { $($field),* } = *$palette;
        vec![$((stringify!($field), css($field))),*]
    }};
}

fn colors(palette: &Palette) -> Vec<(&'static str, String)> {
    colors!(palette;
        sidebar, sidebar_foreground, sidebar_muted, sidebar_raised, sidebar_border,
        background, surface, surface_raised, code, border, border_strong,
        foreground, muted, faint, accent, accent_soft, accent_foreground,
        primary, primary_foreground, link,
        success, success_soft, warning, warning_soft, danger, danger_soft,
        agent, agent_soft,
    )
}

fn role(name: &str, role: Type) -> Vec<(String, String)> {
    let Type {
        size,
        line,
        letter_spacing,
    } = role;
    vec![
        (format!("type-{name}-size"), length(size)),
        (
            format!("type-{name}-line"),
            line.map_or_else(|| "var(--line-host)".to_owned(), length),
        ),
        (
            format!("type-{name}-tracking"),
            letter_spacing.map_or_else(
                || "normal".to_owned(),
                |spacing| pixels(f64::from(f32::from(spacing))),
            ),
        ),
    ]
}

fn face(name: &str, face: Face) -> Vec<(String, String)> {
    let Face {
        side,
        text,
        weight,
        corner: _,
    } = face;
    let mut vars = vec![(format!("{name}-side"), length(side))];
    vars.extend(role(name, text));
    vars.push((
        format!("{name}-weight"),
        weight.map_or_else(|| "normal".to_owned(), |weight| number(f64::from(weight.0))),
    ));
    vars
}

fn ladder(ladder: &Ladder) -> Vec<(String, String)> {
    let Ladder {
        touch: _,
        header,
        row,
        row_tall,
        strip,
        sheet_row,
        control,
        hit,
        avatar,
        avatar_inline,
        avatar_sheet,
        avatar_detail,
        icon,
        icon_row,
        icon_sheet,
        display,
        large_title,
        big_title,
        heading,
        title,
        body,
        label,
        small,
        secondary,
        caption,
        tiny,
        eyebrow,
        code,
    } = *ladder;
    let lengths = [
        ("header", header),
        ("row", row),
        ("row-tall", row_tall),
        ("strip", strip),
        ("sheet-row", sheet_row),
        ("control", control),
        ("hit", hit),
        ("icon", icon),
        ("icon-row", icon_row),
        ("icon-sheet", icon_sheet),
    ];
    let mut vars: Vec<(String, String)> = lengths
        .into_iter()
        .map(|(name, value)| (name.to_owned(), length(value)))
        .collect();
    for (name, value) in [
        ("avatar", avatar),
        ("avatar-inline", avatar_inline),
        ("avatar-sheet", avatar_sheet),
        ("avatar-detail", avatar_detail),
    ] {
        vars.extend(face(name, value));
    }
    for (name, value) in [
        ("display", display),
        ("large-title", large_title),
        ("big-title", big_title),
        ("heading", heading),
        ("title", title),
        ("body", body),
        ("label", label),
        ("small", small),
        ("secondary", secondary),
        ("caption", caption),
        ("tiny", tiny),
        ("eyebrow", eyebrow),
        ("code", code),
    ] {
        vars.extend(role(name, value));
    }
    vars
}

fn fixed() -> Vec<(String, String)> {
    let named = [
        ("root", ROOT),
        ("space-hair", spacing::HAIR),
        ("space-xxs", spacing::XXS),
        ("space-xs", spacing::XS),
        ("space-sm", spacing::SM),
        ("space-md", spacing::MD),
        ("space-lg", spacing::LG),
        ("space-block", spacing::BLOCK),
        ("space-xl", spacing::XL),
        ("text-title", type_scale::TITLE),
        ("text-section", type_scale::SECTION),
        ("text-body", type_scale::BODY),
        ("text-secondary", type_scale::SECONDARY),
        ("text-caption", type_scale::CAPTION),
        ("text-mono", type_scale::MONO),
        ("radius-control", radius::CONTROL),
        ("radius-card", radius::CARD),
        ("radius-pill", radius::PILL),
        ("compact-below", width::COMPACT_BELOW),
        ("wide-from", width::WIDE_FROM),
        ("width-number", width::NUMBER),
        ("width-label", width::LABEL),
        ("width-column", width::COLUMN),
        ("width-side", width::SIDE),
        ("width-detail", width::DETAIL),
        ("touch-primary", height::touch::PRIMARY),
        ("touch-small", height::touch::SMALL),
        ("touch-segmented", height::touch::SEGMENTED),
        ("touch-badge", height::touch::BADGE),
        ("touch-icon-empty", height::touch::ICON_EMPTY),
    ];
    named
        .into_iter()
        .map(|(name, value)| (name.to_owned(), pixels(value)))
        .collect()
}

fn weights() -> Vec<(String, String)> {
    [
        ("weight-regular", weight::REGULAR),
        ("weight-medium", weight::MEDIUM),
        ("weight-strong", weight::STRONG),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), number(value)))
    .collect()
}

fn block(selector: &str, vars: impl IntoIterator<Item = (String, String)>) -> String {
    let lines: String = vars
        .into_iter()
        .map(|(name, value)| format!("  --{name}: {value};\n"))
        .collect();
    format!("{selector} {{\n{lines}}}\n")
}

fn named_colors(palette: &Palette) -> Vec<(String, String)> {
    colors(palette)
        .into_iter()
        .map(|(name, value)| (name.replace('_', "-"), value))
        .collect()
}

fn generated() -> String {
    [
        format!("/* Generated from programs crates/sdk/design and crates/sdk/view/src/design.rs by `{REGENERATE}`. */\n"),
        block(":root", fixed().into_iter().chain(weights())),
        block(":root, [data-theme=\"light\"]", named_colors(&LIGHT)),
        block("[data-theme=\"dark\"]", named_colors(&DARK)),
        block(":root, [data-ladder=\"pointer\"]", ladder(&POINTER)),
        block("[data-ladder=\"touch\"]", ladder(&TOUCH)),
    ]
    .join("\n")
}

#[test]
fn the_committed_kit_tokens_are_the_ones_the_ladders_and_palettes_give() {
    let tokens = generated();
    if std::env::var("KIT_TOKENS").as_deref() == Ok("write") {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web/kit-tokens.css");
        std::fs::write(&path, &tokens).unwrap();
        return;
    }
    assert!(
        COMMITTED == tokens,
        "web/kit-tokens.css is not what the kit gives; run `{REGENERATE}`"
    );
}

#[test]
fn every_palette_field_and_ladder_rung_is_a_token() {
    let tokens = generated();
    for name in ["--sidebar-foreground", "--agent-soft", "--border-strong"] {
        assert_eq!(tokens.matches(name).count(), 2, "{name} in light and dark");
    }
    for name in [
        "--hit:",
        "--type-eyebrow-tracking:",
        "--avatar-detail-side:",
    ] {
        assert_eq!(
            tokens.matches(name).count(),
            2,
            "{name} in pointer and touch"
        );
    }
    assert!(tokens.contains("--hit: 24px;") && tokens.contains("--hit: 44px;"));
}
