//! What a gallery draws: its pages on a ground of their own colours, following a finger from one to the
//! next, what is seen and Close over them, and under them how far what moves has played, Download and what
//! zooms where a pointer presses it.
use view::accesskit::{Action as Asked, ActionData, Live};
use view::design::{Answered, Ladder, PlayAct, play_line};
use view::motion::{Curve, Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::FullBleed;
use view::wire::gpui::StyleRefinement;
use view::wire::interactivity::TouchPhase;
use view::{CursorStyle, Div, FontWeight, Img, ModalOverlay, Stateful, modal_overlay};

use crate::gallery::{Action, Direction, Draw, Gallery, Pages, Step};
use crate::ground;
use crate::place::opens_in_place;
use crate::shortcuts::{FIT, ZOOM_IN, ZOOM_OUT};

const TURNS: Timing = Timing {
    duration_ms: 460,
    delay_ms: 0,
    curve: Curve {
        bezier: Some([0.35, 0., 0.2, 1.]),
        spring_damping: None,
        steps: None,
    },
};
const DOT: f32 = 6.;
const DOTS_APART: f32 = 14.;
const DOTS_BELOW: f32 = 22.;
const INSET: Pixels = px(24.);

/// The view a gallery is drawn by: where what is pressed in it goes, and what stands on a page that
/// draws no picture.
pub trait Viewing: Sized + 'static {
    type Pages: Pages;

    fn act(&mut self, action: Action, cx: &mut Context<Self>);
    fn close(&mut self, cx: &mut Context<Self>);
    fn gallery(&self) -> Option<Entity<Gallery<Self::Pages>>>;
    fn save(&mut self, cx: &mut Context<Self>);
    fn saving(&self, gallery: &Gallery<Self::Pages>, cx: &App) -> Saving;

    fn instead(
        &self,
        _gallery: &Gallery<Self::Pages>,
        _at: usize,
        _cx: &mut Context<Self>,
        _theme: &Theme,
        _ladder: &Ladder,
    ) -> Option<AnyElement> {
        None
    }

    /// How far what `instead` drew on the page seen has played, as [`PlayLine::in_a_row`] draws it.
    ///
    /// [`PlayLine::in_a_row`]: view::design::PlayLine::in_a_row
    fn line_instead(
        &self,
        _gallery: &Gallery<Self::Pages>,
        _cx: &mut Context<Self>,
        _theme: &Theme,
        _ladder: &Ladder,
    ) -> Option<AnyElement> {
        None
    }

    fn beside_download(
        &self,
        _gallery: &Gallery<Self::Pages>,
        _cx: &mut Context<Self>,
        _theme: &Theme,
        _ladder: &Ladder,
    ) -> Option<AnyElement> {
        None
    }
}

/// How saving the file on the page seen stands: whether its bytes are held to be saved, and why it was
/// last refused.
pub struct Saving {
    pub is_held: bool,
    pub is_under_way: bool,
    pub saved: Option<Answered>,
    pub refused: Option<String>,
}

/// How a modal lies in the view it covers.
#[derive(Clone, Copy)]
pub struct Around {
    inset: Pixels,
    backdrop: Hsla,
}

impl Around {
    pub fn dim() -> Self {
        Self {
            inset: INSET,
            backdrop: hsla(0., 0., 0., 0.55),
        }
    }

    pub fn plain() -> Self {
        Self {
            inset: INSET,
            backdrop: ground::plain(),
        }
    }

    pub fn backdrop(self) -> Hsla {
        self.backdrop
    }

    pub fn a_gallery(reads_colours: bool) -> Self {
        match reads_colours {
            true => Self {
                inset: px(0.),
                backdrop: Hsla::transparent_black(),
            },
            false => Self::dim(),
        }
    }
}

pub fn over(
    id: &'static str,
    (label, around): (String, Around),
    base: impl IntoElement,
    modal: Option<impl IntoElement>,
) -> ModalOverlay {
    modal_overlay(id, label, base, modal)
        .flex()
        .items_center()
        .justify_center()
        .p(around.inset)
        .backdrop(around.backdrop)
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn acts<V: Viewing>(action: Action, cx: &mut Context<V>) -> Press {
    Box::new(cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| view.act(action, cx)))
}

fn closes<V: Viewing>(cx: &mut Context<V>) -> Press {
    Box::new(cx.listener(|view: &mut V, _: &ClickEvent, _, cx| view.close(cx)))
}

fn saves<V: Viewing>(cx: &mut Context<V>) -> Press {
    Box::new(cx.listener(|view: &mut V, _: &ClickEvent, _, cx| view.save(cx)))
}

fn tool(
    id: &'static str,
    glyph: &'static str,
    label: Words,
    enabled: bool,
    theme: &Theme,
    press: Press,
) -> AnyElement {
    let ladder = &design::POINTER;
    let glyph = design::icon(glyph, ladder.icon);
    design::icon_button(id, glyph, label, ladder, theme, press)
        .enabled(enabled)
        .told_on_hover()
        .into_any_element()
}

fn under(ground: Hsla) -> impl IntoElement + use<> {
    div()
        .id("gallery/under")
        .absolute()
        .inset_0()
        .bg(ground)
        .motion(design::fades_in())
}

fn piece(at: usize) -> String {
    format!("gallery/picture/{at}")
}

/// The picture of a page as it plays, with what the host says of it going to the gallery.
fn playing<V: Viewing>(
    view: &V,
    gallery: &Gallery<V::Pages>,
    at: usize,
    picture: Img,
) -> Stateful<Img> {
    let held = view.gallery();
    let told = move |state: &MediaState, _: &mut Window, app: &mut App| {
        if let Some(gallery) = &held {
            gallery.update(app, |gallery, cx| gallery.told(at, state, cx));
        }
    };
    gallery.played(at).of_a_picture(piece(at), picture, told)
}

fn line<V: Viewing>(
    view: &V,
    gallery: &Gallery<V::Pages>,
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if gallery.size().is_none() {
        return view.line_instead(gallery, cx, theme, ladder);
    }
    let held = view.gallery();
    let does = move |act: &PlayAct, _: &mut Window, app: &mut App| {
        if let Some(gallery) = &held {
            gallery.update(app, |gallery, cx| gallery.play(act.clone(), cx));
        }
    };
    let at = gallery.selected();
    let played = gallery.played(at);
    let line = play_line("gallery/play", piece(at), &played, does)?;
    Some(line.in_a_row(ladder, theme).into_any_element())
}

fn image(
    draw: &Draw,
    picture: Stateful<Img>,
    name: String,
    front: Option<String>,
    theme: Theme,
) -> AnyElement {
    let (dx, dy) = (draw.left, draw.top);
    let not_shown = say!(name_cant_be_shown_here, name);
    let picture = picture
        .object_fit(ObjectFit::Contain)
        .size_full()
        .with_loading(move || div().size_full().bg(theme.surface).into_any_element())
        .with_fallback(move || {
            let said = design::quiet(not_shown.clone(), &theme)
                .p(design::space::SM)
                .overflow_hidden();
            div()
                .absolute()
                .left(px((-dx).max(0.)))
                .top(px((-dy).max(0.)))
                .child(said)
                .into_any_element()
        });
    div()
        .id("gallery/image")
        .absolute()
        .left(px(dx))
        .top(px(dy))
        .w(px(draw.width))
        .h(px(draw.height))
        .when_some(front, |image, place| {
            (image.role(Role::Image).aria_label(name)).motion(opens_in_place(place))
        })
        .child(picture)
        .into_any_element()
}

fn grounds<P: Pages>(gallery: &Gallery<P>) -> Vec<AnyElement> {
    let mut near: Vec<_> = gallery.near().collect();
    near.sort_unstable();
    let change = gallery.held().is_none().then_some(TURNS);
    let soaks = Motion {
        enter: Some(Enter {
            pose: Pose {
                style: Some(StyleRefinement::default().opacity(0.)),
                ..Default::default()
            },
            timing: TURNS,
            ..Default::default()
        }),
        change,
        ..Default::default()
    };
    let drawn = near.into_iter().filter_map(|at| {
        let ground = div()
            .id(format!("gallery/ground/{at}"))
            .absolute()
            .inset_0()
            .bg(ground::soaked(gallery.ground(at))?)
            .opacity(gallery.covers(at))
            .motion(soaks.clone());
        Some(ground.into_any_element())
    });
    drawn.collect()
}

fn dots<P: Pages>(gallery: &Gallery<P>, theme: &Theme) -> Option<AnyElement> {
    let pages = gallery.count();
    let fits = pages as f32 * DOTS_APART <= gallery.wide();
    let told = pages > 1 && fits;
    if !told {
        return None;
    }
    let top = gallery.below(gallery.size())? + DOTS_BELOW - DOT / 2.;
    let dot = |at: usize| {
        let colour = match at == gallery.selected() {
            true => theme.foreground,
            false => theme.faint,
        };
        div().size(px(DOT)).rounded_full().bg(colour)
    };
    let row = div()
        .id("gallery/dots")
        .absolute()
        .left_0()
        .top(px(top))
        .w_full()
        .flex()
        .justify_center()
        .gap(px(DOTS_APART - DOT))
        .motion(design::eases(TURNS))
        .children((0..pages).map(dot));
    Some(row.into_any_element())
}

fn pages<V: Viewing>(
    view: &V,
    gallery: &Gallery<V::Pages>,
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let settles = gallery.held().is_none();
    let mut drawn = Vec::new();
    for at in gallery.near() {
        let front = at == gallery.selected();
        let left = match (gallery.left(at), front) {
            (Some(left), _) => left,
            (None, true) => 0.,
            (None, false) => continue,
        };
        let page = div()
            .id(format!("gallery/page/{at}"))
            .absolute()
            .top_0()
            .left(px(left))
            .size_full()
            .when(settles, |page| page.motion(design::eases(TURNS)))
            .children(shown(view, gallery, at, cx, theme, ladder));
        drawn.push(page.into_any_element());
    }
    drawn
}

fn shown<V: Viewing>(
    view: &V,
    gallery: &Gallery<V::Pages>,
    at: usize,
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let Some((picture, size)) = gallery.pages.picture(at) else {
        return view.instead(gallery, at, cx, theme, ladder);
    };
    let front = at == gallery.selected();
    let draw = match front {
        true => gallery.draw(size),
        false => gallery.draw_beside(size),
    };
    let place = front.then(|| gallery.place().name());
    let name = gallery.pages.name(at).to_owned();
    let picture = playing(view, gallery, at, picture);
    Some(image(&draw?, picture, name, place, *theme))
}

fn stage<V: Viewing>(
    gallery: &Gallery<V::Pages>,
    pages: Vec<AnyElement>,
    touch: bool,
    cx: &mut Context<V>,
    theme: &Theme,
) -> impl IntoElement + use<V> {
    let bounds = cx.listener(|view: &mut V, bounds: &Bounds<Pixels>, _, cx| {
        view.act(Action::Bounds(*bounds), cx)
    });
    let pinch = cx.listener(|view: &mut V, event: &PinchEvent, _, cx| {
        let action = match TouchPhase::from(event.phase) {
            TouchPhase::Cancelled => Action::Leave,
            _ => Action::Pinch(event.position, event.delta),
        };
        view.act(action, cx);
    });
    let wheel = cx.listener(|view: &mut V, event: &ScrollWheelEvent, window, cx| {
        let phase = TouchPhase::from(event.touch_phase);
        let action = if event.modifiers.modified() {
            Action::Leave
        } else {
            let line = design::POINTER.body.line.unwrap_or(design::POINTER.row);
            let delta = event.delta.pixel_delta(line.to_pixels(window.rem_size()));
            Action::Wheel(phase, delta.x.into(), delta.y.into())
        };
        view.act(action, cx);
    });
    let press = cx.listener(|view: &mut V, event: &MouseDownEvent, _, cx| {
        view.act(Action::Press(event.position), cx)
    });
    let drag = cx.listener(|view: &mut V, event: &MouseMoveEvent, _, cx| {
        let action = match event.pressed_button {
            Some(MouseButton::Left) => Action::Drag(event.position),
            _ => Action::Release,
        };
        view.act(action, cx);
    });
    let release = |view: &mut V, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<V>| {
        view.act(Action::Release, cx)
    };
    let hover = cx.listener(|view: &mut V, inside: &bool, _, cx| {
        if !inside {
            view.act(Action::Leave, cx);
        }
    });
    let stage = div()
        .id("gallery/stage")
        .role(Role::Group)
        .aria_label(gallery.name().to_owned())
        .relative()
        .size_full()
        .overflow_hidden()
        .when(!gallery.reads_colours(), |stage| {
            stage.child(under(theme.surface_raised))
        })
        .on_scroll_wheel(wheel)
        .on_pinch(pinch)
        .when(!touch, |stage| stage.on_hover(hover))
        .when(gallery.zoomed(), |stage| {
            let cursor = match gallery.dragging() {
                true => CursorStyle::ClosedHand,
                false => CursorStyle::OpenHand,
            };
            stage
                .cursor(cursor)
                .on_mouse_down(MouseButton::Left, press)
                .on_mouse_move(drag)
                .on_mouse_up(MouseButton::Left, cx.listener(release))
                .on_mouse_up_out(MouseButton::Left, cx.listener(release))
        })
        .children(pages);
    sensor("gallery/room", stage)
        .flex_1()
        .min_h_0()
        .w_full()
        .on_bounds(bounds)
}

fn keys(event: &KeyDownEvent) -> Option<Action> {
    let key = &event.keystroke;
    if key.modifiers.modified() {
        return None;
    }
    let direction = match key.key.as_str() {
        "left" => Direction::Left,
        "right" => Direction::Right,
        "up" => Direction::Up,
        "down" => Direction::Down,
        _ => return None,
    };
    Some(Action::Arrow(direction, event.is_held))
}

fn touch_head<V: Viewing>(
    gallery: &Gallery<V::Pages>,
    saving: &Saving,
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let pages = gallery.count();
    let narrow = ladder.narrow;
    let name = div()
        .map(|name| match narrow {
            true => name.line_clamp(2),
            false => name.truncate(),
        })
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(gallery.name().to_owned());
    let turns = |step| {
        let turns = cx.listener(move |view: &mut V, _: &(), _, cx| {
            view.act(Action::Select(step), cx);
        });
        move |_: Option<&ActionData>, window: &mut Window, app: &mut App| turns(&(), window, app)
    };
    let place = (pages > 1).then(|| {
        let at = gallery.selected() + 1;
        div()
            .id("gallery/place")
            .role(Role::Slider)
            .aria_label(say!(file_shown))
            .aria_value(gallery.turn())
            .aria_numeric_value(at as f64)
            .aria_min_numeric_value(1.)
            .aria_max_numeric_value(pages as f64)
            .aria_numeric_value_step(1.)
            .on_a11y_action(Asked::Increment, turns(Step::Next))
            .on_a11y_action(Asked::Decrement, turns(Step::Previous))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(gallery.turn())
    });
    let save = {
        let said = say!(downloaded_name, name = gallery.name());
        let glyph = design::done_icon("download", said, saving.saved, ladder.icon, theme);
        let label = crate::sentences::download;
        design::icon_button("gallery/save", glyph, label, ladder, theme, saves(cx))
            .enabled(saving.is_held)
            .busy(saving.is_under_way)
    };
    let close = {
        let glyph = design::icon("x", ladder.icon);
        let label = crate::sentences::close_gallery;
        design::icon_button("gallery/close", glyph, label, ladder, theme, closes(cx))
    };
    let named = div()
        .min_w_0()
        .flex()
        .flex_col()
        .child(name)
        .children(place);
    let head = div().w_full().flex_none().flex();
    match narrow {
        true => (head.flex_col().px(design::space::SM))
            .child(div().flex().justify_end().child(save).child(close))
            .child(named),
        false => (head.h(ladder.header).items_center())
            .pl(design::space::BLOCK)
            .pr(design::space::XS)
            .child(named.flex_1())
            .child(save)
            .child(close),
    }
}

fn unsaved(saving: &Saving, theme: &Theme, ladder: &Ladder) -> Option<Stateful<Div>> {
    let why = saving.refused.clone()?;
    let line = div()
        .id("gallery/unsaved")
        .role(Role::Alert)
        .aria_live(Live::Assertive)
        .aria_label(why.clone())
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(why);
    Some(line)
}

fn bar() -> Div {
    div()
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::LG)
        .py(design::space::SM)
}

fn head<V: Viewing>(gallery: &Gallery<V::Pages>, cx: &mut Context<V>, theme: &Theme) -> Div {
    let pages = gallery.count();
    let steps = (pages > 1).then(|| {
        [
            tool(
                "gallery/previous",
                "chevron-left",
                crate::sentences::previous,
                gallery.can_step(Step::Previous),
                theme,
                acts(Action::Select(Step::Previous), cx),
            ),
            div()
                .child(format!("{} / {pages}", gallery.selected() + 1))
                .into_any_element(),
            tool(
                "gallery/next",
                "chevron-right",
                crate::sentences::next,
                gallery.can_step(Step::Next),
                theme,
                acts(Action::Select(Step::Next), cx),
            ),
            div().flex_1().into_any_element(),
        ]
    });
    let name = gallery.name().to_owned();
    bar()
        .child(div().flex_1().min_w_0().truncate().child(name))
        .children(steps.into_iter().flatten())
        .child(tool(
            "gallery/close",
            "x",
            crate::sentences::close_gallery,
            true,
            theme,
            closes(cx),
        ))
}

fn zoom<V: Viewing>(
    gallery: &Gallery<V::Pages>,
    size: (u32, u32),
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let draw = gallery.draw(size);
    let scale = draw.as_ref().map(|draw| {
        let factor = format!("{:.2}", draw.factor);
        format!("{}×", factor.trim_end_matches('0').trim_end_matches('.'))
    });
    let fit = design::button(
        "gallery/fit",
        crate::sentences::fit,
        ladder,
        theme,
        acts(Action::Fit, cx),
    );
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(tool(
            "gallery/shrink",
            "minus",
            crate::sentences::zoom_out_by_its_key,
            gallery.zoomed(),
            theme,
            acts(Action::Shrink, cx),
        ))
        .child(div().children(scale))
        .child(tool(
            "gallery/grow",
            "plus",
            crate::sentences::zoom_in,
            draw.is_some(),
            theme,
            acts(Action::Grow, cx),
        ))
        .child(fit.enabled(gallery.zoomed()))
}

fn foot<V: Viewing>(
    view: &V,
    gallery: &Gallery<V::Pages>,
    saving: &Saving,
    line: Option<AnyElement>,
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let zoom = (gallery.size()).map(|size| zoom(gallery, size, cx, theme, ladder));
    let save = design::button(
        "gallery/save",
        crate::sentences::download,
        ladder,
        theme,
        saves(cx),
    );
    bar()
        .flex_wrap()
        .children(zoom)
        .child(
            div()
                .when(line.is_none(), |rest| rest.flex_1())
                .children(unsaved(saving, theme, ladder)),
        )
        .children(line)
        .child(
            save.enabled(saving.is_held)
                .busy(saving.is_under_way)
                .result(crate::sentences::downloaded, saving.saved),
        )
        .children(view.beside_download(gallery, cx, theme, ladder))
}

pub fn whole<V: Viewing>(
    view: &V,
    gallery: &Gallery<V::Pages>,
    cx: &mut Context<V>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let reads_colours = gallery.reads_colours();
    let theme = &match reads_colours {
        true => ground::over_it(),
        false => *theme,
    };
    let touch = ladder.touch;
    let saving = &view.saving(gallery, cx);
    let pages = pages(view, gallery, cx, theme, ladder);
    let stage = stage(gallery, pages, touch, cx, theme);
    let key = cx.listener(|view: &mut V, event: &KeyDownEvent, _, cx| {
        if let Some(action) = keys(event) {
            view.act(action, cx);
        }
    });
    let looks = |action: Action| {
        cx.listener(move |view: &mut V, _: &KeyDownEvent, _, cx| view.act(action, cx))
    };
    let whole = div()
        .id("gallery")
        .role(Role::Group)
        .aria_label(gallery.name().to_owned())
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .focusable()
        .on_key_down(key)
        .consumes_keys(["left", "right", "up", "down"])
        .on_shortcut(ZOOM_IN, looks(Action::Grow))
        .on_shortcut(ZOOM_OUT, looks(Action::Shrink))
        .on_shortcut(FIT, looks(Action::Fit))
        .when(reads_colours, |whole| {
            let is_seen = gallery.has_its_room();
            whole
                .full_bleed(FullBleed { dark: is_seen })
                .text_color(theme.foreground)
                .map(|whole| match is_seen {
                    true => whole
                        .child(under(ground::plain()))
                        .children(grounds(gallery)),
                    false => whole.opacity(0.),
                })
        })
        .child(gallery.says(cx));
    let line = line(view, gallery, cx, theme, ladder);
    let dots = dots(gallery, theme).filter(|_| line.is_none());
    match touch {
        true => whole
            .child(touch_head(gallery, saving, cx, theme, ladder))
            .children(unsaved(saving, theme, ladder).map(|why| {
                div()
                    .px(design::space::BLOCK)
                    .pb(design::space::SM)
                    .child(why)
            }))
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(stage)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .h(ladder.header)
                            .px(design::space::SM)
                            .children(line),
                    )
                    .children(dots),
            ),
        false => whole
            .child(head(gallery, cx, theme))
            .child(stage)
            .child(foot(view, gallery, saving, line, cx, theme, ladder)),
    }
}
