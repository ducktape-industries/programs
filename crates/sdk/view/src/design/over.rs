//! What a view says over its own content: a line that a press or a refusal brings lies over the top of
//! what comes after it and takes no room, so nothing the person is about to press moves as it comes
//! or as it goes. What was refused goes by itself once there was time to read it, and at once where
//! its reader puts it away. A line stays only where what it says still is so and is shown nowhere
//! else here: a write nobody answered, words that were not saved on a page that is not open, a link that
//! opened nothing.
use super::answers::reading_ms;
use super::{Ladder, arrives, icon, icon_button, space, text};
use crate::prelude::*;
use crate::{Div, Fitted, Stateful, deferred, fitted};
use std::rc::Rc;
use std::time::Duration;

pub const DISMISS: Words = crate::sentences::dismiss;
const OF_THE_PANE_AT_MOST: f32 = 0.35;
const ROOM_FOR_A_FEW_LINES: Pixels = px(120.);
const REFUSED_STANDS_MS: u32 = 5000;
const LONGEST_REFUSED_MS: u32 = 15000;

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

pub fn standing_line(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(space::BLOCK)
        .py(space::MD)
        .bg(theme.warning_soft)
        .text_color(theme.muted)
        .text_type(text::SECONDARY)
}

/// A line that stays for as long as what it says is so.
pub fn stays_over_content(id: impl Into<ElementId>, line: impl IntoElement, theme: &Theme) -> Div {
    let shown = holds_presses(id).child(line);
    lies_over(leaves_the_pane_in_sight(shown), theme)
}

#[derive(IntoElement)]
struct GoesOnceRead<F>
where
    F: Fn(&(), &mut Window, &mut App) + 'static,
{
    words: SharedString,
    shown: AnyElement,
    goes: F,
}

impl<F> RenderOnce for GoesOnceRead<F>
where
    F: Fn(&(), &mut Window, &mut App) + 'static,
{
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let stands = reading_ms(&self.words).clamp(REFUSED_STANDS_MS, LONGEST_REFUSED_MS);
        let stands = Duration::from_millis(stands.into());
        cx.goes_once_read(self.words, stands, self.goes);
        self.shown
    }
}

/// `shown`, which says `words` that were refused: `goes`, the act that puts it away, runs by itself
/// once there was time to read them. Its time is counted within the element with an id around it, and
/// needs `Capability::Clock`. The words come up anew, for their whole time, once a frame was drawn
/// without them: a view lets go of what was refused as the person acts again.
pub fn goes_once_read(
    words: impl Into<SharedString>,
    shown: impl IntoElement,
    goes: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    GoesOnceRead {
        words: words.into(),
        shown: shown.into_any_element(),
        goes,
    }
}

/// What a line's own × or Dismiss does as it is pressed.
pub type PutAway = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn by_a_press_or_by_itself(
    goes: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> (PutAway, impl Fn(&(), &mut Window, &mut App) + 'static) {
    let goes = Rc::new(goes);
    let pressed = goes.clone();
    let put_away = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
        pressed(&(), window, cx);
    };
    let by_itself = move |read: &(), window: &mut Window, cx: &mut App| goes(read, window, cx);
    (Box::new(put_away), by_itself)
}

/// A line that says `words` and goes by itself, as [`goes_once_read`], drawn by `line` with what its
/// own × or Dismiss does.
pub fn goes_over_content<E: IntoElement>(
    id: impl Into<ElementId>,
    words: impl Into<SharedString>,
    theme: &Theme,
    goes: impl Fn(&(), &mut Window, &mut App) + 'static,
    line: impl FnOnce(PutAway) -> E,
) -> Div {
    let (put_away, by_itself) = by_a_press_or_by_itself(goes);
    let line = goes_once_read(words, line(put_away), by_itself);
    stays_over_content(id, line, theme)
}

/// `said`, which says `words`, on `line` with a × of its own. It goes by itself, as
/// [`goes_once_read`].
pub fn goes_line(
    id: &'static str,
    words: impl Into<SharedString>,
    said: impl IntoElement,
    line: Div,
    ladder: &Ladder,
    theme: &Theme,
    goes: impl Fn(&(), &mut Window, &mut App) + 'static,
) -> Div {
    let (put_away, by_itself) = by_a_press_or_by_itself(goes);
    let line = with_a_cross(id, said, line, ladder, theme, put_away);
    let line = goes_once_read(words, line, by_itself);
    lies_over(holds_presses(id).child(line), theme)
}

/// `said` on `line` with a × of its own, there until that is pressed or what it says is so no more.
pub fn stays_line(
    id: &'static str,
    said: impl IntoElement,
    line: Div,
    ladder: &Ladder,
    theme: &Theme,
    dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let line = with_a_cross(id, said, line, ladder, theme, dismiss);
    lies_over(holds_presses(id).child(line), theme)
}

/// That the link the app opened here names nothing the view shows, by its `route`, there until the
/// reader goes on or its × is pressed: nothing else here says it.
pub fn opens_nothing(
    route: &str,
    ladder: &Ladder,
    theme: &Theme,
    dismiss: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let line = div()
        .px(space::BLOCK)
        .py(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_type(text::SECONDARY)
        .text_color(theme.muted);
    let said = super::announced(div().id("link-opens-nothing-words"));
    let said = said.child(nothing_opened(route));
    stays_line(OPENS_NOTHING, said, line, ladder, theme, dismiss)
}

pub const OPENS_NOTHING: &str = "link-opens-nothing";

/// What a view says of a link that names nothing it shows.
pub fn nothing_opened(route: &str) -> String {
    say!(link_opens_nothing_here, route)
}

fn with_a_cross(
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
    line.flex()
        .items_center()
        .gap(space::SM)
        .child(leaves_the_pane_in_sight(said))
        .child(dismiss)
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
            let said = "Not yours";
            let refused = goes_line("refused", said, said, line, ladder, &theme, |_, _, _| {});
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
