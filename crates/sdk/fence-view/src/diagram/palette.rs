//! The diagram's colours from the reader's theme, so a diagram draws in the app's light or dark
//! palette; the type sizes and the spacing stay mermaid's.
use gpui::{Hsla, Rgba};
use rusty_mermaid_core as mermaid;
use view::Theme;

pub fn diagram_theme(theme: &Theme) -> mermaid::Theme {
    let base = match theme.dark {
        true => mermaid::Theme::dark(),
        false => mermaid::Theme::light(),
    };
    let c = color;
    let raised = theme.background.blend(theme.surface_raised);
    mermaid::Theme {
        node_fill: c(raised),
        node_stroke: c(theme.border_strong),
        node_text: c(theme.foreground),
        edge_stroke: c(theme.muted),
        edge_label_text: c(theme.foreground),
        edge_label_bg: c(theme.background),
        start_fill: c(theme.foreground),
        end_inner_fill: c(theme.foreground),
        composite_fill: c(theme.surface),
        composite_stroke: c(theme.border_strong),
        composite_label: c(theme.foreground),
        note_fill: c(theme.warning_soft),
        note_stroke: c(theme.warning),
        note_text: c(theme.foreground),
        subgraph_fill: c(theme.surface),
        subgraph_stroke: c(theme.border),
        subgraph_label: c(theme.muted),
        divider_stroke: c(theme.border),
        region_stroke: c(theme.border),
        lifeline_stroke: c(theme.border_strong),
        activation_fill: c(theme.accent_soft),
        activation_stroke: c(theme.accent),
        grid_stroke: c(theme.border),
        muted_text: c(theme.muted),
        face_fill: c(theme.warning_soft),
        detail_stroke: c(theme.foreground),
        background: c(theme.background),
        ..base
    }
}

fn color(hsla: Hsla) -> mermaid::Color {
    let rgba = Rgba::from(hsla);
    let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
    mermaid::Color {
        r: byte(rgba.r),
        g: byte(rgba.g),
        b: byte(rgba.b),
        a: byte(rgba.a),
    }
}
