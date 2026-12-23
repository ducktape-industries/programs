//! Each wait's mark: the loading circle, the loader-circle glyph turning once per beat on a repeat,
//! and three dots, each lit in turn by a repeating motion of one step per dot.
use super::*;
use crate::wire;

fn repeat(node: &wire::Node) -> &wire::Leg {
    node.interactivity()
        .and_then(|interactivity| interactivity.motion.as_ref())
        .and_then(|motion| motion.repeat.as_ref())
        .expect("a repeating mark")
}

fn glyph(node: &wire::Node) -> &str {
    match &node.children()[0] {
        wire::Node::Svg {
            source: wire::SvgSource::Asset(path),
            ..
        } => path,
        _ => panic!("the circle is a glyph"),
    }
}

#[test]
fn the_loading_circle_is_the_loader_circle_glyph_turning_once_each_beat() {
    let theme = Theme::light();
    let (mark, _, _) =
        crate::testing::lower(|_: &mut Context<()>| spinner("spinner", "Reading", &theme));
    assert_eq!(glyph(&mark), format!("icons/{LOADING_CIRCLE}.svg"));
    let turn = repeat(&mark);
    assert_eq!(turn.pose.rotate_turns, Some(1.));
    assert_eq!(turn.timing, TURN);
    assert!(!turn.alternate, "it turns one way, never back");
}

#[test]
fn a_line_waiting_keeps_its_words_and_turns_the_circle_after_them() {
    let theme = Theme::light();
    let (line, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        spinner_after(div().id("saving").child("Saving"), "Saving", &theme)
    });
    let children = line.children();
    assert_eq!(children.len(), 2);
    assert!(
        matches!(&children[0], wire::Node::Text(_)),
        "the words come first"
    );
    assert_eq!(repeat(&children[1]).pose.rotate_turns, Some(1.));
}

#[test]
fn a_pane_waiting_is_a_status_whose_circle_follows_its_words() {
    let theme = Theme::light();
    let (line, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        waiting("reading", "Reading the canvases", &theme)
    });
    let children = line.children();
    assert!(matches!(&children[0], wire::Node::Text(_)));
    assert_eq!(glyph(&children[1]), format!("icons/{LOADING_CIRCLE}.svg"));
}

#[test]
fn the_dots_are_three_each_lit_in_turn_by_a_stepped_repeat() {
    let theme = Theme::light();
    let (mark, styles, _) =
        crate::testing::lower(|_: &mut Context<()>| dots("dots", "Sending", &theme));
    let dots = mark.children();
    assert_eq!(dots.len(), 3);
    for (place, dot) in dots.iter().enumerate() {
        assert!(!matches!(dot, wire::Node::Svg { .. }), "no glyph");
        let repeat = repeat(dot);
        assert_eq!(repeat.timing.curve.steps, Some(3));
        assert_eq!(repeat.timing.duration_ms, 3 * DOT_STEP_MS);
        assert_eq!(repeat.timing.delay_ms, place as u32 * DOT_STEP_MS);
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
fn two_lines_waiting_under_one_parent_file_each_mark_under_its_own_line() {
    let theme = Theme::light();
    let (parent, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        div()
            .id("sections")
            .child(spinner_after(
                div().id("active").child("Reading"),
                "Reading",
                &theme,
            ))
            .child(dots_after(
                div().id("waiting").child("Sending"),
                "Sending",
                &theme,
            ))
    });
    assert_eq!(parent.children().len(), 2);
}

#[test]
fn toned_dots_light_in_the_tone_they_are_given() {
    let white = gpui::white();
    let (mark, styles, _) =
        crate::testing::lower(|_: &mut Context<()>| dots_toned("dots", "Ringing", white));
    for dot in mark.children() {
        let lit = styles[dot.style().expect("a styled dot")]
            .background
            .clone();
        assert_eq!(lit, Some(white.into()));
        let unlit = repeat(dot)
            .pose
            .style
            .and_then(|style| styles[style].background.clone());
        assert_eq!(unlit, Some(gpui::rgba(0xffffff80).into()));
    }
}

#[test]
fn a_light_goes_over_words_under_way_and_an_older_host_has_them_breathe() {
    let theme = Theme::light();
    let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
        gleams(div().id("thinking").child("thinking"), theme.agent, &theme)
    });
    let motion = node.interactivity().and_then(|said| said.motion.as_ref());
    let light = motion.and_then(|motion| motion.light.as_ref());
    let light = light.expect("a light over the words");
    assert!(
        light.rest > 0. && light.rest < 1.,
        "read between two lights"
    );
    let steps = light.timing.curve.steps.expect("a round in steps");
    let a_second = steps * 1000 / light.timing.duration_ms;
    assert_eq!(a_second, 30, "the window sleeps every other frame");
    let look = |id: wire::StyleId| &styles[id];
    assert_eq!(
        look(node.style().expect("styled words")).text.color,
        Some(theme.agent)
    );
    let breath = repeat(&node);
    assert!(breath.alternate, "out and back in");
    let out = look(breath.pose.style.expect("a pose with a look"));
    assert_eq!(out.text.color, Some(theme.muted));
    assert_eq!(out.opacity, None);
}

#[test]
fn the_top_bar_is_a_busy_status_whose_run_crosses_the_pane_again_and_again() {
    let theme = Theme::light();
    let (bar, _, _) =
        crate::testing::lower(|_: &mut Context<()>| top_bar("again", "Searching", &theme));
    let said = bar.interactivity().expect("a named bar");
    assert_eq!(said.role, Some(Role::Status));
    assert_eq!(said.aria.value.as_deref(), Some("Searching"));
    crate::testing::assert_accessible(&bar);
    assert!(!repeat(&bar.children()[0]).alternate);
}

#[test]
fn an_icon_whose_press_is_done_is_a_check() {
    let theme = Theme::light();
    let path = |done: bool| {
        let (icon, styles, _) = crate::testing::lower(|_: &mut Context<()>| {
            done_icon("copy", done, text::BODY, &theme)
        });
        let shown = |face: &&wire::Node| {
            let look = &styles[face.style().expect("a styled glyph")];
            look.opacity == Some(1.)
        };
        glyph(icon.children().iter().find(shown).expect("one glyph shows")).to_owned()
    };
    assert_eq!(path(false), "icons/copy.svg");
    assert_eq!(path(true), "icons/check.svg");
}

fn repeats(node: &wire::Node) -> usize {
    let interactivity = node.interactivity();
    let motion = interactivity.and_then(|interactivity| interactivity.motion.as_ref());
    let own = motion.is_some_and(|motion| motion.repeat.is_some());
    usize::from(own) + node.children().iter().map(repeats).sum::<usize>()
}

#[test]
fn a_chart_breathes_in_its_place_until_its_data_comes_and_then_rests() {
    let theme = Theme::light();
    let (coming, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        chart_to_come("rate", "Hit rate", "Reading the hit rate", &POINTER, &theme)
    });
    let span = Span {
        from: 0,
        to: 2,
        picked: None,
    };
    let (came, _, _) = crate::testing::lower(|_: &mut Context<()>| {
        chart(
            "rate",
            "Hit rate",
            Series::default(),
            span,
            &POINTER,
            &theme,
        )
    });
    assert_eq!([repeats(&coming), repeats(&came)], [1, 0]);
}
