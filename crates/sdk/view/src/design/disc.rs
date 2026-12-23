//! A round button in ink, as the one that plays a voice: its plate gives under a press while the box
//! a press lands in stays, no smaller than [`Ladder::hit`] each way and reaching past what it draws.
use super::{Ladder, Plate, focus_shown, takes_press};
use crate::prelude::*;
use crate::{Div, Rems, Theme};

pub fn disc_button<F>(
    id: impl Into<ElementId>,
    glyph: impl IntoElement,
    name: impl Into<SharedString>,
    side: Rems,
    click: Option<F>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let ground = match click {
        Some(_) => theme.primary,
        None => theme.faint,
    };
    let plate = Plate {
        ground: Some(ground),
        ..Default::default()
    };
    let plate = plate.drawn(false, click.is_some(), ladder);
    let face = div()
        .relative()
        .size(side)
        .flex()
        .items_center()
        .justify_center()
        .children(plate.map(|plate| plate.rounded_full()))
        .child(glyph);
    let box_side = Rems(ladder.hit.0.max(side.0));
    let reach = Rems((box_side.0 - side.0) / 2.);
    let button = div()
        .id(id)
        .absolute()
        .top(-reach)
        .left(-reach)
        .size(box_side)
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_color(theme.primary_foreground)
        .role(Role::Button)
        .aria_label(name)
        .child(face);
    let button = match click {
        Some(click) => {
            let button = focus_shown(button, theme, |style| style);
            takes_press(button, None, click).cursor_pointer()
        }
        None => button.aria_disabled(true),
    };
    div().relative().flex_none().size(side).child(button)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{POINTER, TOUCH, icon, rem};
    use crate::wire;

    fn drawn(ladder: &Ladder, live: bool) -> (wire::Node, wire::Styles) {
        let theme = Theme::light();
        let click = live.then_some(|_: &ClickEvent, _: &mut Window, _: &mut App| {});
        let glyph = icon("play", ladder.icon);
        let disc = disc_button("disc", glyph, "Play", rem(28.), click, ladder, &theme);
        let (node, styles, _) = crate::testing::lower(|_: &mut Context<()>| disc);
        (node, styles)
    }

    #[test]
    fn a_disc_lays_out_at_its_side_and_takes_a_press_a_fingers_box_wide() {
        for (ladder, reaches) in [(POINTER, rem(28.)), (TOUCH, TOUCH.hit)] {
            let (node, styles) = drawn(&ladder, true);
            let side = |node: &wire::Node| styles[node.style().expect("styled")].size.width;
            assert_eq!(side(&node), Some(rem(28.).into()));
            let button = &node.children()[0];
            assert_eq!(side(button), Some(reaches.into()));
            let control = button.interactivity().expect("a button");
            assert_eq!(control.aria.label.as_deref(), Some("Play"));
            assert!(control.on_click.is_some());
            assert!(wire::audit(&node).is_empty());
        }
    }

    #[test]
    fn a_disc_with_nothing_to_do_says_so_and_takes_no_press() {
        let (node, _) = drawn(&POINTER, false);
        let control = node.children()[0].interactivity().expect("a button");
        assert!(control.on_click.is_none());
        assert_eq!(control.aria.disabled, Some(true));
    }
}
