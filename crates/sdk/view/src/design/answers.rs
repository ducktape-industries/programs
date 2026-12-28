//! What a press answers for a moment: a check plays over the control it came from, or a cross where
//! what was asked was refused, and the control is back by itself. The host draws it out and in, so a
//! view has nothing to clear and nothing here says that a press was once answered.
use std::cell::RefCell;
use std::collections::HashMap;

use super::morphs::said_and_back;
use super::over::lies_over;
use super::{CHANGE, DONE, FAILED, comes_from, fades_from, icon, joins, rem, space};
use crate::context::Render;
use crate::methods::ClipboardWrite;
use crate::motion::{Motion, Pose};
use crate::prelude::*;
use crate::wire::Timing;
use crate::{Div, Hsla, Rems, Stateful, Svg};
use gpui::StyleRefinement;

pub(super) const STANDS_MS: u32 = 1500;
const COMES_AT: f32 = 0.6;
const LINE_ROOM: Rems = rem(64.);
const IS_SEEN_MS: u32 = 1000;
const A_LETTER_IS_READ_MS: u32 = 60;
const LONGEST_READ_MS: u32 = 8000;
const LATIN_ENDS: char = '\u{250}';

pub(super) const GOES: Timing = Timing {
    delay_ms: STANDS_MS,
    ..CHANGE
};

/// How long `said` takes to be seen and read. A letter outside the Latin alphabet, a Korean syllable
/// say, is read as two of its letters are.
pub(super) fn reading_ms(said: &str) -> u32 {
    let letters = said.chars().map(|letter| match letter < LATIN_ENDS {
        true => 1,
        false => 2,
    });
    let letters = letters.fold(0, u32::saturating_add);
    IS_SEEN_MS.saturating_add(letters.saturating_mul(A_LETTER_IS_READ_MS))
}

fn once_read(said: &str) -> Timing {
    Timing {
        delay_ms: reading_ms(said).clamp(STANDS_MS, LONGEST_READ_MS),
        ..CHANGE
    }
}

const RETURNS: Timing = Timing {
    delay_ms: STANDS_MS + CHANGE.duration_ms,
    ..CHANGE
};

/// How a press was answered. `times` tells one answer from the next, so each plays anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Answered {
    pub times: u64,
    pub is_refused: bool,
}

impl Answered {
    pub(super) fn tone(self, theme: &Theme) -> Hsla {
        match self.is_refused {
            true => theme.danger,
            false => theme.success,
        }
    }

    pub(super) fn mark(self, side: Rems, theme: &Theme) -> Svg {
        let glyph = match self.is_refused {
            true => FAILED,
            false => DONE,
        };
        icon(glyph, side).text_color(self.tone(theme))
    }
}

/// What an answer says: a press that was done, and one that was refused, "Failed" unless its view
/// says why.
#[derive(Clone)]
pub struct AnswerWords {
    pub done: SharedString,
    pub refused: SharedString,
}

impl AnswerWords {
    pub(super) fn of(&self, answered: Answered) -> &SharedString {
        match answered.is_refused {
            true => &self.refused,
            false => &self.done,
        }
    }
}

impl<S: Into<SharedString>> From<S> for AnswerWords {
    fn from(done: S) -> Self {
        Self {
            done: done.into(),
            refused: says!("Failed", "실패").into(),
        }
    }
}

#[derive(Clone, Copy)]
struct Answer {
    answered: Answered,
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
        self.answer_after(cx.renders(), control, false);
    }

    pub fn refuse(&mut self, control: impl Into<SharedString>, cx: &App) {
        self.answer_after(cx.renders(), control, true);
    }

    fn answer_after(&mut self, drawn: u64, control: impl Into<SharedString>, is_refused: bool) {
        self.times += 1;
        let answered = Answered {
            times: self.times,
            is_refused,
        };
        let answer = Answer { answered, drawn };
        self.given.get_mut().insert(control.into(), answer);
    }

    pub fn of(&self, control: &str, cx: &App) -> Option<Answered> {
        self.of_in(cx.render_now(), control)
    }

    fn of_in(&self, render: impl Into<Render>, control: &str) -> Option<Answered> {
        let render = render.into();
        let mut given = self.given.borrow_mut();
        let answer = given.get_mut(control)?;
        if !render.follows(answer.drawn) {
            given.remove(control);
            return None;
        }
        answer.drawn = render.at;
        Some(answer.answered)
    }

    pub fn under(&self, prefix: &str, cx: &App) -> Vec<Answered> {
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

/// Copies `text` and answers `control`'s press with how it went: a browser may refuse it, and says so
/// late. The host logs why.
pub fn copies<V: 'static>(
    text: String,
    control: impl Into<SharedString>,
    answers: fn(&mut V) -> &mut Answers,
    cx: &mut Context<V>,
) {
    let control = control.into();
    let written = cx.host().ask::<ClipboardWrite>(text);
    let landed = cx.land(written, move |view, written, cx| {
        match written {
            Ok(()) => answers(view).give(control, cx),
            Err(_) => answers(view).refuse(control, cx),
        }
        cx.notify();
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
    said: impl Into<AnswerWords>,
    answered: Answered,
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
    let comes = div()
        .id("comes")
        .motion(comes_from(small, CHANGE))
        .child(answered.mark(side, theme));
    let said = said.into().of(answered).clone();
    passes(("done", answered.times), said, fades_from(1., GOES)).child(comes)
}

pub fn done_icon(
    glyph: &str,
    said: impl Into<AnswerWords>,
    answer: Option<Answered>,
    side: Rems,
    theme: &Theme,
) -> Stateful<Div> {
    let resting = icon(glyph, side);
    let mark = div().id("done-icon").relative().size(side).flex_none();
    let Some(answered) = answer else {
        return mark.child(resting);
    };
    let times = answered.times;
    let back = div()
        .id(("back", times))
        .motion(joins(fades_from(0., RETURNS)))
        .child(resting);
    let done = done_mark(said, answered, side, theme).absolute().inset_0();
    let goes = div()
        .id(("goes", times))
        .absolute()
        .inset_0()
        .opacity(0.)
        .motion(joins(fades_from(1., CHANGE)))
        .child(icon(glyph, side));
    mark.child(back).child(done).child(goes)
}

pub fn done_words(
    label: &str,
    said: impl Into<AnswerWords>,
    answer: Option<Answered>,
    theme: &Theme,
) -> Div {
    let said = said.into();
    let line = || div().flex().items_center().whitespace_nowrap();
    let room = || line().h_0().overflow_hidden().invisible();
    let shown = match answer {
        Some(answered) => said_and_back(label, said.of(answered), answered, theme),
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
                .child(said.done)
                .child(icon(DONE, rem(::design::height::ICON))),
        )
        .child(shown)
}

pub(super) fn done_ground(answered: Answered, theme: &Theme) -> Stateful<Div> {
    let ground = match answered.is_refused {
        true => theme.danger_soft,
        false => theme.success_soft,
    };
    div()
        .id(("ground", answered.times))
        .absolute()
        .opacity(0.)
        .bg(ground)
        .motion(joins(fades_from(1., GOES)))
}

/// `line`, whose words are `said`, for as long as it takes to read them, and none where the press was
/// refused: what was refused is `goes_line`'s to say.
pub fn done_line(
    said: impl Into<SharedString>,
    answered: Answered,
    line: impl IntoElement,
    theme: &Theme,
) -> Option<Div> {
    if answered.is_refused {
        return None;
    }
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
    let shown = passes(("line", answered.times), said, comes_from(stands, goes))
        .max_h(px(0.))
        .overflow_hidden()
        .child(line);
    Some(lies_over(shown, theme))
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

    fn done(times: u64) -> Answered {
        Answered {
            times,
            is_refused: false,
        }
    }

    fn refused(times: u64) -> Answered {
        Answered {
            times,
            is_refused: true,
        }
    }

    fn played(
        answer: Option<Answered>,
        copy: impl FnOnce(Option<Answered>) -> AnyElement,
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
                played(Some(done(times)), copy),
                [["icons/check.svg"], ["icons/copy.svg"]]
            );
        }
        assert_eq!(
            played(Some(refused(3)), copy),
            [["icons/circle-x.svg"], ["icons/copy.svg"]]
        );
    }

    #[test]
    fn a_copy_icon_is_back_only_once_its_check_has_gone() {
        let theme = Theme::light();
        let copy =
            |_: &mut Context<()>| done_icon("copy", "Copied", Some(done(1)), rem(14.), &theme);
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
        let says = |label: &'static str, said: &'static str, answer: Option<Answered>| {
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
        for shown in says("Copy", "Copied", Some(done(1))) {
            let [stands, rests] = shown;
            assert_eq!(stands, ["Cop", "ied", "icons/check.svg"]);
            assert_eq!(rests, ["Cop", "y"], "the letters both begin with stand");
        }
        for shown in says("Copy link", "Link copied", Some(done(1))) {
            let [stands, rests] = shown;
            assert_eq!(stands, ["Link copied", "icons/check.svg"]);
            assert_eq!(rests, ["Copy link"]);
        }
        for shown in says("Copy", "Copied", Some(refused(1))) {
            let [stands, rests] = shown;
            assert_eq!(stands, ["Failed", "icons/circle-x.svg"]);
            assert_eq!(rests, ["Copy"]);
        }
    }

    #[test]
    fn an_answering_line_stands_as_long_as_it_takes_to_read() {
        let theme = Theme::light();
        let stands = |said: String| {
            let line = done_line(said.clone(), done(1), said.clone(), &theme);
            let (node, ..) = crate::testing::lower(|_: &mut Context<()>| line.expect("a line"));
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
        let line = |answer: Option<Answered>| {
            let answered = answer.expect("a press answered");
            let line = done_line("Link copied", answered, "Link copied", &theme);
            line.expect("a line").into_any_element()
        };
        assert_eq!(
            played(Some(done(1)), line),
            [vec!["Link copied".to_owned()], vec![]]
        );
        let of_a_refusal = done_line("Link copied", refused(2), "Link copied", &theme);
        assert!(of_a_refusal.is_none(), "nothing was copied");
    }

    #[test]
    fn a_control_is_answered_while_it_stands_and_never_after_it_has_gone() {
        let mut answers = Answers::default();
        assert_eq!(answers.of_in(4u64, "copy"), None);
        answers.answer_after(4, "copy", false);
        assert_eq!(answers.of_in(5u64, "copy"), Some(done(1)));
        assert_eq!(answers.of_in(6u64, "copy"), Some(done(1)));
        answers.answer_after(6, "copy", true);
        assert_eq!(
            answers.of_in(7u64, "copy"),
            Some(refused(2)),
            "it plays once more"
        );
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
        answers.answer_after(4, "copy", false);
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
        let shown: [(Answered, &[&str]); 3] = [
            (done(1), &["Cop", "y"]),
            (done(2), &["Cop", "y"]),
            (refused(3), &["Copy"]),
        ];
        for (answered, letters) in shown {
            let mark = done_icon("copy", "Copied", Some(answered), rem(14.), &theme);
            assert_eq!(at_the_press(mark.into_any_element()), ["icons/copy.svg"]);
            let words = done_words("Copy", "Copied", Some(answered), &theme);
            assert_eq!(at_the_press(words.into_any_element()), letters);
        }
    }
}
