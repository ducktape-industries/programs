//! An act that can't be taken back, done by sliding a knob to the end of its track: let go short of
//! the end, the knob goes back and nothing is done. A key or a screen reader does it by a press, on
//! the knob where a pointer takes hold of it and on the track where a finger slides it.
use super::{Ladder, joins, rem, ring_shadow, space, swells};
use crate::methods::Haptic;
use crate::prelude::*;
use crate::wire::Pans;
use crate::wire::interactivity::TouchPhase;
use crate::{CursorStyle, Div, FontWeight, Rems, relative};
use gpui::{Rgba, white};
use serde::{Deserialize, Serialize};

const TRACK: Rems = rem(260.);
const TALL: Rems = rem(40.);
const TALL_TOUCH: Rems = rem(52.);
const INSET: Rems = rem(4.);
const POINTS: [f32; 3] = [0.35, 0.6, 0.85];

/// Where a [`slide_to`]'s knob is, kept by the view that draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Slid {
    way: f32,
    moved: f32,
    held: bool,
}

impl Slid {
    fn laid(&mut self, way: f32) -> bool {
        let laid = Self {
            way,
            ..Self::default()
        };
        std::mem::replace(self, laid) != laid
    }

    fn goes(&mut self, by: f32) -> bool {
        let there = self.at_the_end();
        self.held = true;
        self.moved = (self.moved + by).clamp(0., self.way);
        !there && self.at_the_end()
    }

    fn at_the_end(&self) -> bool {
        self.way > 0. && self.moved >= self.way - 1.
    }

    fn let_go(&mut self) -> bool {
        let done = self.held && self.at_the_end();
        *self = Self {
            way: self.way,
            ..Self::default()
        };
        done
    }

    fn share(&self) -> f32 {
        match self.way > 0. {
            true => self.moved / self.way,
            false => 0.,
        }
    }
}

/// What a [`slide_to`] says: before it is slid, once it has been, and the mark on its knob.
#[derive(Clone, Copy)]
pub struct Says {
    pub slide: &'static str,
    pub done: &'static str,
    pub glyph: &'static str,
}

type Act<V> = std::rc::Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

fn by_a_press<V: 'static>(
    act: Act<V>,
    cx: &Context<V>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<V> {
    cx.listener(move |view: &mut V, event: &ClickEvent, window, cx| {
        if matches!(event, ClickEvent::Keyboard(_)) {
            act(view, window, cx);
        }
    })
}

pub fn slide_verbs(track: AnyElement, cancel: impl IntoElement, ladder: &Ladder) -> Div {
    div()
        .flex()
        .gap(space::SM)
        .when(ladder.touch, |verbs| verbs.flex_col())
        .when(!ladder.touch, |verbs| verbs.flex_wrap().items_center())
        .child(track)
        .child(cancel)
}

#[allow(clippy::too_many_arguments)]
pub fn slide_to<V: 'static>(
    id: &str,
    says: Says,
    (slid, acting): (Slid, bool),
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<V>,
    at: fn(&mut V) -> &mut Slid,
    act: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
) -> AnyElement {
    let act: Act<V> = std::rc::Rc::new(
        move |view: &mut V, window: &mut Window, cx: &mut Context<V>| {
            act(view, window, cx);
            cx.notify();
        },
    );
    let part = |part: &str| ElementId::Name(format!("{id}-{part}").into());
    let tall = match ladder.touch {
        true => TALL_TOUCH,
        false => TALL,
    };
    let knob = tall - INSET * 2.;
    let gone = match acting {
        true => 1.,
        false => slid.share(),
    };
    let moves = match slid.held {
        true => super::stands(),
        false => super::eases(super::CHANGE),
    };
    let laid = cx.listener(move |view: &mut V, room: &Bounds<Pixels>, window, cx| {
        let way = room.size.width - knob.to_pixels(window.rem_size());
        if at(view).laid(f32::from(way).max(0.)) {
            cx.notify();
        }
    });
    let dragged = cx.listener(move |view: &mut V, (by, _): &(Pixels, Pixels), _, cx| {
        if at(view).goes(f32::from(*by)) {
            cx.haptic(Haptic::Catch);
        }
        cx.notify();
    });
    let does = act.clone();
    let let_go = cx.listener(move |view: &mut V, _: &(), window, cx| {
        if at(view).let_go() {
            does(view, window, cx);
        }
        cx.notify();
    });
    let does = act.clone();
    let panned = cx.listener(move |view: &mut V, event: &ScrollWheelEvent, window, cx| {
        let slid = at(view);
        match TouchPhase::from(event.touch_phase) {
            TouchPhase::Started => slid.held = true,
            TouchPhase::Moved if slid.held => {
                if slid.goes(f32::from(event.delta.pixel_delta(px(1.)).x)) {
                    cx.haptic(Haptic::Catch);
                }
            }
            TouchPhase::Moved => return,
            TouchPhase::Ended => {
                if slid.let_go() {
                    does(view, window, cx);
                }
            }
            TouchPhase::Cancelled => {
                slid.moved = 0.;
                slid.held = false;
            }
        }
        cx.notify();
    });
    let does = act.clone();
    let stepped = cx.listener(move |view: &mut V, event: &KeyDownEvent, window, cx| {
        if matches!(event.keystroke.key.as_str(), "right" | "end") {
            does(view, window, cx);
        }
    });

    let mark = match acting {
        true => div()
            .id(part("done"))
            .motion(joins(swells()))
            .child(super::icon("check", ladder.icon)),
        false => div()
            .id(part("mark"))
            .child(super::icon(says.glyph, ladder.icon_row)),
    };
    let face = div()
        .size(knob)
        .flex()
        .items_center()
        .justify_center()
        .bg(white())
        .text_color(theme.danger)
        .child(mark);
    let gripped = !ladder.touch && !acting;
    let face = match gripped {
        false => face.into_any_element(),
        true => resize_handle(part("grip"), face)
            .cursor(CursorStyle::PointingHand)
            .on_drag(dragged)
            .on_release(let_go)
            .role(Role::Button)
            .aria_label(says.slide)
            .focusable()
            .tab_stop(true)
            .focus_visible(|style| style.shadow(vec![ring_shadow(theme.accent, 2., false)]))
            .on_click(by_a_press(act.clone(), cx))
            .on_key_down(stepped)
            .into_any_element(),
    };
    let left = match acting {
        true => px(slid.way),
        false => px(slid.moved),
    };
    let knob = div()
        .id(part("knob"))
        .absolute()
        .top_0()
        .left(left)
        .motion(moves.clone())
        .child(face);
    let room = sensor(part("room"), div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(laid);
    let room = div().absolute().inset(INSET).child(room).child(knob);

    let points = POINTS.map(|shown| {
        super::icon("chevron-right", ladder.icon_row)
            .mr(rem(-6.))
            .opacity(shown)
    });
    let words = div()
        .id(part("words"))
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .gap(space::XS)
        .text_color(theme.danger)
        .opacity((1. - gone * 2.2).max(0.))
        .motion(moves.clone())
        .child(says.slide)
        .child(div().flex().children(points));
    let done = acting.then(|| {
        div()
            .id(part("said"))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .text_color(white())
            .motion(joins(super::fades_in()))
            .child(says.done)
    });

    div()
        .id(ElementId::Name(id.to_owned().into()))
        .relative()
        .h(tall)
        .when(ladder.touch, |track| track.w_full())
        .when(!ladder.touch, |track| track.w(TRACK).max_w(relative(1.)))
        .flex_none()
        .overflow_hidden()
        .bg(between(theme.danger_soft, theme.danger, gone))
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .motion(moves)
        .when(!gripped, |track| {
            let said = if acting { says.done } else { says.slide };
            track.role(Role::Button).aria_label(said)
        })
        .when(acting, |track| track.aria_busy(true).aria_disabled(true))
        .when(ladder.touch && !acting, |track| {
            (track.focusable().on_click(by_a_press(act, cx)))
                .on_scroll_wheel(panned)
                .pans(Pans::Right)
        })
        .child(words)
        .children(done)
        .child(room)
        .into_any_element()
}

fn between(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let (from, to) = (Rgba::from(from), Rgba::from(to));
    let mix = |from: f32, to: f32| from + (to - from) * share;
    Rgba {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::super::POINTER;
    use super::*;
    use crate::testing::TestAppContext;

    #[derive(Default, Serialize, Deserialize)]
    struct Leaving {
        slid: Slid,
        left: u32,
    }

    impl View for Leaving {
        const NAME: &'static str = "Leaving";
    }

    impl Render for Leaving {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let says = Says {
                slide: "Slide to leave",
                done: "Left",
                glyph: "log-out",
            };
            let (at, theme) = ((self.slid, false), Theme::light());
            slide_to(
                "leave",
                says,
                at,
                &POINTER,
                &theme,
                cx,
                |leaving| &mut leaving.slid,
                |leaving: &mut Self, _, _| leaving.left += 1,
            )
        }
    }

    #[test]
    fn the_knob_is_a_button_to_a_reader_and_its_press_does_it_once() {
        let mut cx = TestAppContext::new();
        let leaving = cx.open::<Leaving>();
        cx.run_until_parked();
        let knob = cx.interactivity("leave-grip");
        assert_eq!(knob.role, Some(Role::Button));
        assert_eq!(knob.aria.label.as_deref(), Some("Slide to leave"));
        cx.simulate_enter("Slide to leave");
        cx.run_until_parked();
        let left = |cx: &mut TestAppContext| cx.update(&leaving, |leaving, _, _| leaving.left);
        assert_eq!(left(&mut cx), 1);
        cx.simulate_focus("leave-grip");
        cx.simulate_key_down("leave-grip", "right");
        cx.run_until_parked();
        assert_eq!(left(&mut cx), 2, "and so does the arrow it goes along");
    }

    fn laid(way: f32) -> Slid {
        let mut slid = Slid::default();
        assert!(slid.laid(way));
        slid
    }

    #[test]
    fn only_a_knob_let_go_at_the_end_does_it() {
        let mut slid = laid(200.);
        assert!(!slid.goes(150.));
        assert!(!slid.let_go());
        assert_eq!(slid.share(), 0., "it goes back");
        assert!(!slid.goes(150.));
        assert!(slid.goes(80.), "it is felt coming to the end");
        assert_eq!(slid.share(), 1., "it stops at the end");
        assert!(!slid.goes(5.), "and not again while it stands there");
        assert!(slid.let_go());
        assert!(!slid.let_go(), "and does it once");
    }

    #[test]
    fn a_flick_takes_the_knob_no_farther_than_the_finger_did() {
        let mut slid = laid(200.);
        slid.goes(120.);
        assert!(!slid.let_go());
        assert!(!slid.held, "the glide after it moves nothing");
        assert!(!slid.let_go(), "and its end does nothing");
    }

    #[test]
    fn a_track_that_went_with_the_knob_held_comes_back_at_rest() {
        let mut slid = laid(200.);
        slid.goes(150.);
        assert!(slid.laid(200.));
        assert_eq!(slid, laid(200.));
    }

    #[test]
    fn a_track_not_laid_out_yet_does_nothing() {
        let mut slid = Slid::default();
        slid.goes(500.);
        assert!(!slid.let_go());
    }
}
