//! What a press answers for a moment: a check plays over the control it came from, and the control
//! is back by itself. The host draws it out and in, so a view has nothing to clear and nothing here
//! says that a press was once answered.
use std::cell::RefCell;
use std::collections::HashMap;

use super::morphs::said_and_back;
use super::over::lies_over;
use super::{CHANGE, DONE, comes_from, fades_from, icon, joins, rem, space};
use crate::context::Render;
use crate::methods::ClipboardWrite;
use crate::motion::{Motion, Pose};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Rems, Stateful, Svg};
use gpui::StyleRefinement;

pub(super) const STANDS_MS: u32 = 1500;
const COMES_AT: f32 = 0.6;
const LINE_ROOM: Rems = rem(64.);
const IS_SEEN_MS: u32 = 1000;
const A_LETTER_IS_READ_MS: u32 = 60;
const LONGEST_READ_MS: u32 = 8000;

pub(super) const GOES: Timing = Timing {
    delay_ms: STANDS_MS,
    ..CHANGE
};

fn once_read(said: &str) -> Timing {
    let letters = u32::try_from(said.chars().count()).unwrap_or(u32::MAX);
    let reads = letters.saturating_mul(A_LETTER_IS_READ_MS);
    let stands = IS_SEEN_MS.saturating_add(reads);
    Timing {
        delay_ms: stands.clamp(STANDS_MS, LONGEST_READ_MS),
        ..CHANGE
    }
}

const RETURNS: Timing = Timing {
    delay_ms: STANDS_MS + CHANGE.duration_ms,
    ..CHANGE
};

#[derive(Clone, Copy)]
struct Answer {
    times: u64,
    drawn: u64,
}

/// The controls whose press was answered, each asked for by the name its view gave it.
#[derive(Default)]
pub struct Answers {
    times: u64,
    given: RefCell<HashMap<SharedString, Answer>>,
}

impl Answers {
    pub fn give(&mut self, control: impl Into<SharedString>, cx: &App) {
        self.give_after(cx.renders(), control);
    }

    fn give_after(&mut self, drawn: u64, control: impl Into<SharedString>) {
        self.times += 1;
        let answer = Answer {
            times: self.times,
            drawn,
        };
        self.given.get_mut().insert(control.into(), answer);
    }

    pub fn of(&self, control: &str, cx: &App) -> Option<u64> {
        self.of_in(cx.render_now(), control)
    }

    fn of_in(&self, render: impl Into<Render>, control: &str) -> Option<u64> {
        let render = render.into();
        let mut given = self.given.borrow_mut();
        let answer = given.get_mut(control)?;
        if !render.follows(answer.drawn) {
            given.remove(control);
            return None;
        }
        answer.drawn = render.at;
        Some(answer.times)
    }

    pub fn under(&self, prefix: &str, cx: &App) -> Vec<u64> {
        let given = self.given.borrow();
        let mut under: Vec<SharedString> = given
            .keys()
            .filter(|control| control.starts_with(prefix))
            .cloned()
            .collect();
        drop(given);
        under.sort();
        (under.iter())
            .filter_map(|control| self.of(control, cx))
            .collect()
    }

    pub fn rest(&mut self) {
        self.given.get_mut().clear();
    }
}

pub fn copies<V: 'static>(
    text: String,
    control: impl Into<SharedString>,
    answers: fn(&mut V) -> &mut Answers,
    cx: &mut Context<V>,
) {
    let control = control.into();
    let written = cx.host().ask::<ClipboardWrite>(text);
    let landed = cx.land(written, move |view, written, cx| match written {
        Ok(()) => {
            answers(view).give(control, cx);
            cx.notify();
        }
        Err(refusal) => cx.host().log(format!("the clipboard refused: {refusal}")),
    });
    landed.detach();
}

pub(super) fn passes(id: impl Into<ElementId>, said: SharedString, shown: Motion) -> Stateful<Div> {
    div()
        .id(id)
        .opacity(0.)
        .motion(joins(shown))
        .role(Role::Status)
        .aria_live(gpui::accesskit::Live::Polite)
        .aria_label(said.clone())
        .aria_value(said)
}

pub fn done_mark(
    said: impl Into<SharedString>,
    times: u64,
    side: Rems,
    theme: &Theme,
) -> Stateful<Div> {
    let small = Pose {
        style: Some(StyleRefinement {
            opacity: Some(0.),
            ..Default::default()
        }),
        scale: Some(COMES_AT),
        ..Default::default()
    };
    let check = icon(DONE, side).text_color(theme.success);
    let comes = div()
        .id("comes")
        .motion(comes_from(small, CHANGE))
        .child(check);
    passes(("done", times), said.into(), fades_from(1., GOES)).child(comes)
}

pub fn done_icon(
    glyph: &str,
    said: impl Into<SharedString>,
    answer: Option<u64>,
    side: Rems,
    theme: &Theme,
) -> Stateful<Div> {
    let resting = icon(glyph, side);
    let mark = div().id("done-icon").relative().size(side).flex_none();
    let Some(times) = answer else {
        return mark.child(resting);
    };
    let back = div()
        .id(("back", times))
        .motion(joins(fades_from(0., RETURNS)))
        .child(resting);
    let done = done_mark(said, times, side, theme).absolute().inset_0();
    let goes = div()
        .id(("goes", times))
        .absolute()
        .inset_0()
        .opacity(0.)
        .motion(joins(fades_from(1., CHANGE)))
        .child(icon(glyph, side));
    mark.child(back).child(done).child(goes)
}

pub fn done_words(label: &str, said: &str, answer: Option<u64>, theme: &Theme) -> Div {
    let line = || div().flex().items_center().whitespace_nowrap();
    let room = || line().h_0().overflow_hidden().invisible();
    let shown = match answer {
        Some(times) => said_and_back(label, said, times, theme),
        None => line().child(label.to_owned()),
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(room().child(label.to_owned()))
        .child(
            room()
                .gap(space::XS)
                .child(said.to_owned())
                .child(done_check(theme)),
        )
        .child(shown)
}

pub(super) fn done_ground(times: u64, theme: &Theme) -> Stateful<Div> {
    div()
        .id(("ground", times))
        .absolute()
        .opacity(0.)
        .bg(theme.success_soft)
        .motion(joins(fades_from(1., GOES)))
}

pub fn done_line(
    said: impl Into<SharedString>,
    times: u64,
    line: impl IntoElement,
    theme: &Theme,
) -> Div {
    let said = said.into();
    let mut stands = StyleRefinement {
        opacity: Some(1.),
        ..Default::default()
    };
    stands.max_size.height = Some(LINE_ROOM.into());
    let stands = Pose {
        style: Some(stands),
        ..Default::default()
    };
    let goes = once_read(&said);
    let shown = passes(("line", times), said, comes_from(stands, goes))
        .max_h(px(0.))
        .overflow_hidden()
        .child(line);
    lies_over(shown, theme)
}

pub(super) fn done_check(theme: &Theme) -> Svg {
    icon(DONE, rem(::design::height::ICON)).text_color(theme.success)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{POINTER, TOUCH, button};
    use crate::wire;

    #[derive(Clone, Copy)]
    enum At {
        ThePress,
        TheAnswer,
        Rest,
    }

    fn seen(node: &wire::Node, styles: &wire::Styles, at: At) -> Vec<String> {
        let motion = node.interactivity().and_then(|node| node.motion.as_ref());
        let enter = motion.and_then(|motion| motion.enter.as_ref());
        let holds = enter.filter(|leg| match at {
            At::ThePress => true,
            At::TheAnswer => leg.timing.delay_ms >= STANDS_MS,
            At::Rest => false,
        });
        let held = holds.and_then(|leg| leg.pose.style);
        let look = |id: Option<wire::StyleId>| id.map(|id| styles[id].clone());
        let own = look(node.style()).unwrap_or_default();
        let opacity = look(held).and_then(|held| held.opacity).or(own.opacity);
        let is_hidden = own.visibility == Some(gpui::Visibility::Hidden);
        if is_hidden | (opacity == Some(0.)) {
            return Vec::new();
        }
        let itself = match node {
            wire::Node::Svg {
                source: wire::SvgSource::Asset(path),
                ..
            } => Some(path.clone()),
            _ => node.text().map(str::to_owned),
        };
        let within = node.children().iter();
        let within = within.flat_map(|child| seen(child, styles, at));
        let itself = itself.filter(|words| !words.is_empty());
        itself.into_iter().chain(within).collect()
    }

    fn played(
        answer: Option<u64>,
        copy: impl FnOnce(Option<u64>) -> AnyElement,
    ) -> [Vec<String>; 2] {
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| copy(answer));
        crate::testing::assert_accessible(&node);
        [At::TheAnswer, At::Rest].map(|at| seen(&node, &styles, at))
    }

    #[test]
    fn a_check_stands_over_a_copy_icon_and_the_copy_icon_is_what_rests() {
        let theme = Theme::light();
        let copy =
            |answer| done_icon("copy", "Copied", answer, rem(14.), &theme).into_any_element();
        assert_eq!(played(None, copy), [["icons/copy.svg"], ["icons/copy.svg"]]);
        for times in [1, 2] {
            assert_eq!(
                played(Some(times), copy),
                [["icons/check.svg"], ["icons/copy.svg"]]
            );
        }
    }

    #[test]
    fn a_copy_icon_is_back_only_once_its_check_has_gone() {
        let theme = Theme::light();
        let copy = |_: &mut Context<()>| done_icon("copy", "Copied", Some(1), rem(14.), &theme);
        let (mark, ..) = crate::testing::lower(copy);
        let timed = |of: usize| {
            let motion = mark.children()[of].interactivity().unwrap().motion.as_ref();
            &motion.unwrap().enter.as_ref().unwrap().timing
        };
        let (back, check) = (timed(0), timed(1));
        assert!(back.delay_ms >= check.delay_ms + check.duration_ms);
    }

    #[test]
    fn a_button_says_what_was_done_and_its_own_words_are_what_rests() {
        let theme = Theme::light();
        let says = |label: &'static str, said: &'static str, answer: Option<u64>| {
            [&POINTER, &TOUCH].map(|ladder| {
                played(answer, |answer| {
                    let copy = button("copy", label, ladder, &theme, |_, _, _| {});
                    copy.result(said, answer).into_any_element()
                })
            })
        };
        for shown in says("Copy", "Copied", None) {
            assert_eq!(shown, [["Copy"], ["Copy"]]);
        }
        for shown in says("Copy", "Copied", Some(1)) {
            let [stands, rests] = shown;
            assert_eq!(stands, ["Cop", "ied", "icons/check.svg"]);
            assert_eq!(rests, ["Cop", "y"], "the letters both begin with stand");
        }
        for shown in says("Copy link", "Link copied", Some(1)) {
            let [stands, rests] = shown;
            assert_eq!(stands, ["Link copied", "icons/check.svg"]);
            assert_eq!(rests, ["Copy link"]);
        }
    }

    #[test]
    fn an_answering_line_stands_as_long_as_it_takes_to_read() {
        let theme = Theme::light();
        let stands = |said: String| {
            let line = |_: &mut Context<()>| done_line(said.clone(), 1, said.clone(), &theme);
            let (node, ..) = crate::testing::lower(line);
            let [wire::Node::Deferred { content, .. }] = node.children() else {
                panic!("the line is drawn over what comes after it: {node:?}")
            };
            let motion = content.interactivity().unwrap().motion.as_ref();
            motion.unwrap().enter.as_ref().unwrap().timing.delay_ms
        };
        let copied = stands("Link copied".into());
        let sentence = stands("Done: Move the launch plan into the archive".into());
        assert!(copied >= STANDS_MS);
        assert!(sentence >= 2 * STANDS_MS, "{sentence} ms for a sentence");
        assert_eq!(stands("word ".repeat(400)), LONGEST_READ_MS);
    }

    #[test]
    fn an_answering_line_comes_and_is_gone() {
        let theme = Theme::light();
        let line = |answer: Option<u64>| {
            let times = answer.unwrap_or_default();
            done_line("Link copied", times, "Link copied", &theme).into_any_element()
        };
        assert_eq!(
            played(Some(1), line),
            [vec!["Link copied".to_owned()], vec![]]
        );
    }

    #[test]
    fn a_control_is_answered_while_it_stands_and_never_after_it_has_gone() {
        let mut answers = Answers::default();
        assert_eq!(answers.of_in(4u64, "copy"), None);
        answers.give_after(4, "copy");
        assert_eq!(answers.of_in(5u64, "copy"), Some(1));
        assert_eq!(answers.of_in(6u64, "copy"), Some(1));
        answers.give_after(6, "copy");
        assert_eq!(answers.of_in(7u64, "copy"), Some(2), "it plays once more");
        assert_eq!(answers.of_in(7u64, "link"), None);
        assert_eq!(
            answers.of_in(9u64, "copy"),
            None,
            "render 8 drew no such control"
        );
        assert_eq!(answers.of_in(10u64, "copy"), None);
    }

    #[test]
    fn a_pane_that_comes_back_plays_nothing_over() {
        let mut answers = Answers::default();
        answers.give_after(4, "copy");
        let mut again = Render::from(5);
        again.still = true;
        assert_eq!(answers.of_in(again, "copy"), None);
        assert_eq!(answers.of_in(6u64, "copy"), None);
    }

    #[test]
    fn a_control_is_never_empty_as_its_answer_comes() {
        let theme = Theme::light();
        let at_the_press = |copy: AnyElement| {
            let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| copy);
            seen(&node, &styles, At::ThePress)
        };
        for times in [1, 2] {
            let mark = done_icon("copy", "Copied", Some(times), rem(14.), &theme);
            assert_eq!(at_the_press(mark.into_any_element()), ["icons/copy.svg"]);
            let words = done_words("Copy", "Copied", Some(times), &theme);
            assert_eq!(at_the_press(words.into_any_element()), ["Cop", "y"]);
        }
    }
}
