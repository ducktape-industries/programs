//! What a view says over its own content: a line that a press or a refusal brings lies over the top of
//! what comes after it and takes no room, so nothing the person is about to press moves as it comes
//! or as it goes.
use super::{Ladder, arrives, icon, icon_button, space};
use crate::prelude::*;
use crate::{Div, Fitted, Stateful, deferred, fitted};

pub const DISMISS: Words = Words::new("Dismiss", "닫기");
const OF_THE_PANE_AT_MOST: f32 = 0.35;
const ROOM_FOR_A_FEW_LINES: Pixels = px(120.);

pub(super) fn lies_over(shown: impl Styled + IntoElement, theme: &Theme) -> Div {
    let shown = shown
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bg(theme.background);
    let no_room = div().relative().flex_none().w_full().h_0();
    no_room.child(deferred(shown))
}

fn leaves_the_pane_in_sight(said: Stateful<Div>) -> Fitted<Stateful<Div>> {
    fitted(said.overflow_y_scroll(), |pane, style| {
        let share = pane.height * OF_THE_PANE_AT_MOST;
        style.max_h(share.max(ROOM_FOR_A_FEW_LINES))
    })
}

pub fn passes_over_content(id: impl Into<ElementId>, line: impl IntoElement, theme: &Theme) -> Div {
    let shown = div().id(id).motion(arrives()).child(line);
    lies_over(shown, theme)
}

fn holds_presses(id: impl Into<ElementId>) -> Stateful<Div> {
    let shown = div().id(id).motion(arrives());
    shown.block_mouse_except_scroll()
}

pub fn stays_over_content(id: impl Into<ElementId>, line: impl IntoElement, theme: &Theme) -> Div {
    let shown = holds_presses(id).child(line);
    lies_over(leaves_the_pane_in_sight(shown), theme)
}

pub fn stays_line(
    id: &'static str,
    said: impl IntoElement,
    line: Div,
    ladder: &Ladder,
    theme: &Theme,
    dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let glyph = icon("x", ladder.icon_row);
    let dismiss = icon_button(
        format!("{id}-dismiss"),
        glyph,
        DISMISS,
        ladder,
        theme,
        dismiss,
    );
    let said = div()
        .id(format!("{id}-said"))
        .flex_1()
        .min_w_0()
        .child(said);
    let dismiss = div().flex_none().my(-space::SM).child(dismiss);
    let line = line
        .flex()
        .items_center()
        .gap(space::SM)
        .child(leaves_the_pane_in_sight(said))
        .child(dismiss);
    lies_over(holds_presses(id).child(line), theme)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{Answered, POINTER, TOUCH, done_line, rem};
    use crate::testing::lies_over_content;

    fn stays(ladder: &'static Ladder) -> impl FnOnce(&mut Context<()>) -> Div {
        let theme = Theme::light();
        move |_| {
            let content = div().id("content").child("The list");
            let line = div().px(space::BLOCK).py(space::SM);
            let refused = stays_line("refused", "Not yours", line, ladder, &theme, |_, _, _| {});
            div().child(refused).child(content)
        }
    }

    #[test]
    fn a_line_that_comes_and_goes_takes_no_room_and_hides_what_it_lies_over() {
        let theme = Theme::light();
        for ladder in [&POINTER, &TOUCH] {
            let (tree, styles, _) = crate::testing::lower(stays(ladder));
            crate::testing::assert_accessible(&tree);
            assert!(lies_over_content(&tree, &styles, "refused"));
            assert!(!lies_over_content(&tree, &styles, "content"));
        }
        let done = |_: &mut Context<()>| {
            let line = div().id("done").child("Link copied");
            let answered = Answered {
                times: 1,
                is_refused: false,
            };
            div().children(done_line("Link copied", answered, line, &theme))
        };
        let (tree, styles, _) = crate::testing::lower(done);
        assert!(lies_over_content(&tree, &styles, "done"));
    }

    #[test]
    fn a_line_in_the_flow_or_with_room_of_its_own_does_not_lie_over_the_content() {
        let theme = Theme::light();
        let in_the_flow = |_: &mut Context<()>| div().child(div().id("line").child("Not yours"));
        let (tree, styles, _) = crate::testing::lower(in_the_flow);
        assert!(!lies_over_content(&tree, &styles, "line"));
        let with_room = |_: &mut Context<()>| {
            let shown = div().id("line").absolute().bg(theme.background);
            div().child(div().relative().h(rem(36.)).child(deferred(shown)))
        };
        let (tree, styles, _) = crate::testing::lower(with_room);
        assert!(!lies_over_content(&tree, &styles, "line"));
    }
}
