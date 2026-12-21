//! The in-progress mark: three dots and no picture, each dot lit in turn by a repeating motion of
//! one step per dot that starts one step after the dot before it.
use super::*;
use crate::wire;

#[test]
fn the_mark_is_three_dots_each_lit_in_turn_by_a_stepped_repeat() {
    let theme = Theme::light();
    let (mark, styles, _) =
        crate::testing::lower(|_: &mut Context<()>| in_progress("dots", "Sending", &theme));
    assert!(!matches!(mark, wire::Node::Image { .. }), "no picture");
    let dots = mark.children();
    assert_eq!(dots.len(), 3);
    for (place, dot) in dots.iter().enumerate() {
        assert!(!matches!(dot, wire::Node::Image { .. }), "no picture");
        let repeat = dot
            .interactivity()
            .and_then(|interactivity| interactivity.motion.as_ref())
            .and_then(|motion| motion.repeat.as_ref())
            .expect("each dot repeats");
        assert_eq!(repeat.timing.curve.steps, Some(3));
        assert_eq!(repeat.timing.duration_ms, 3 * IN_PROGRESS_STEP_MS);
        assert_eq!(repeat.timing.delay_ms, place as u32 * IN_PROGRESS_STEP_MS);
        assert!(!repeat.alternate);
        assert_eq!(
            styles[dot.style().expect("a styled dot")].background,
            Some(theme.foreground.into()),
            "a stepped leg holds its start for the first step: the dot's turn"
        );
        assert!(repeat.pose.style.is_some(), "each dot dims toward one look");
    }
}

#[test]
fn a_line_in_progress_keeps_its_words_and_sets_the_mark_after_them() {
    let theme = Theme::light();
    let (line, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        in_progress_after(div().id("saving").child("Saving"), "Saving", &theme)
    });
    let children = line.children();
    assert_eq!(children.len(), 2);
    assert!(
        matches!(&children[0], wire::Node::Text(_)),
        "the words come first"
    );
    assert_eq!(
        children[1].children().len(),
        3,
        "the mark follows the words"
    );
}

#[test]
fn two_lines_in_progress_under_one_parent_file_each_mark_under_its_own_line() {
    let theme = Theme::light();
    let (parent, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        div()
            .id("sections")
            .child(in_progress_after(
                div().id("active").child("Reading"),
                "Reading",
                &theme,
            ))
            .child(in_progress_after(
                div().id("waiting").child("Reading"),
                "Reading",
                &theme,
            ))
    });
    assert_eq!(parent.children().len(), 2);
}

#[test]
fn a_toned_mark_lights_its_dots_in_the_tone_it_is_given() {
    let white = gpui::white();
    let (mark, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
        in_progress_toned("dots", "Reconnecting", white)
    });
    for dot in mark.children() {
        let lit = styles[dot.style().expect("a styled dot")]
            .background
            .clone();
        assert_eq!(lit, Some(white.into()));
        let repeat = dot
            .interactivity()
            .and_then(|interactivity| interactivity.motion.as_ref())
            .and_then(|motion| motion.repeat.as_ref())
            .expect("each dot repeats");
        let unlit = repeat
            .pose
            .style
            .and_then(|style| styles[style].background.clone());
        assert_eq!(unlit, Some(gpui::rgba(0xffffff80).into()));
    }
}
