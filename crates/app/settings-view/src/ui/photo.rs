//! Change photo and Remove photo beside the reader's face, and the crop sheet:
//! the picked picture in a round frame the reader drags, a zoom slider, Cancel
//! and Save. Both designs draw these, each at its own ladder.
use view::accesskit::{Action, ActionData};
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{CursorStyle, Div, Stateful};

use crate::Settings;
use crate::photo::{Crop, FRAME};
use crate::state::Form;
use crate::ui::shared;
use crate::words;

const SHEET: &str = "settings/photo";

/// The two presses, and why the last was refused. They stand apart: the sentence is wider than the
/// presses, so a page gives it a line of its own and they stay where they were pressed.
pub(crate) struct Presses {
    pub(crate) buttons: Div,
    pub(crate) refused: Option<Stateful<Div>>,
}

pub(crate) fn presses(
    view: &Settings,
    number: u64,
    has_picture: bool,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Presses> {
    if !view.reads_files && !has_picture {
        return None;
    }
    let reading = view.photo_opening(number);
    let change = view.reads_files.then(|| {
        let pressed =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.change_photo(number, cx));
        let label = match reading {
            true => words::OPENING,
            false => words::CHANGE_PHOTO,
        };
        design::button("settings/photo/change", label, ladder, theme, pressed)
            .kind(Kind::Outline)
            .small()
            .turns([words::CHANGE_PHOTO, words::OPENING])
            .busy(reading || (view.photo_of == Some(number) && view.change_photo.busy()))
    });
    let remove = has_picture.then(|| {
        let pressed =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.remove_photo(number, cx));
        let label = match view.photo_removing(number) {
            true => words::REMOVING,
            false => words::REMOVE_PHOTO,
        };
        design::button("settings/photo/remove", label, ladder, theme, pressed)
            .kind(Kind::Quiet)
            .small()
            .turns([words::REMOVE_PHOTO, words::REMOVING])
            .busy(view.photo_removing(number))
    });
    let refused = view
        .photo_stopped(number)
        .and_then(|form| refused("settings/photo/refused", form, ladder, theme));
    let buttons = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .children(change)
        .children(remove);
    Some(Presses { buttons, refused })
}

fn refused(id: &str, form: &Form, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let problem = form.problem.as_ref()?;
    let line = div()
        .id(id.to_owned())
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(words::problem_text(problem, ""));
    Some(design::alerted(line))
}

pub(crate) fn sheet(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let photo = view.photo.as_ref()?;
    let size = photo.size();
    let crop = photo.crop;
    let saving = view.change_photo.busy();
    let cancel = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.cancel_photo(cx));
    let save = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.save_photo(cx));
    let save_label = match saving {
        true => words::SAVING,
        false => words::SAVE,
    };
    let verbs = design::form_verbs(
        design::button(
            "settings/photo/cancel",
            words::CANCEL,
            ladder,
            theme,
            cancel,
        )
        .kind(Kind::Quiet),
        design::button("settings/photo/save", save_label, ladder, theme, save)
            .kind(Kind::Primary)
            .turns([words::SAVE, words::SAVING])
            .busy(saving),
    );
    let body = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(frame(view, photo.preview.clone(), size, crop, cx, theme))
        .children(zoom(size, crop, cx.rem_size(), cx, theme))
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(words::PHOTO_HELP),
        )
        .children(refused(
            "settings/photo/save-refused",
            &view.change_photo,
            ladder,
            theme,
        ))
        .child(div().w_full().child(verbs));
    let dismissed = cx.listener(|v: &mut Settings, _: &(), _, cx| v.cancel_photo(cx));
    let sheet = design::sheet(SHEET, words::PHOTO_TITLE, ladder, theme)
        .on_dismiss(dismissed)
        .child(design::sheet_title(
            "settings/photo/head",
            words::PHOTO_TITLE,
            ladder,
            theme,
        ))
        .child(body);
    Some(sheet.into_any_element())
}

fn frame(
    view: &Settings,
    preview: std::sync::Arc<Image>,
    (width, height): (u32, u32),
    crop: Crop,
    cx: &mut Context<Settings>,
    theme: &Theme,
) -> impl IntoElement {
    let side = shared::side(FRAME, cx);
    let scale = side * crop.zoom / width.min(height) as f32;
    let (x, y) = crop.centre;
    let picture = img(preview)
        .absolute()
        .left(px(side / 2. - x * scale))
        .top(px(side / 2. - y * scale))
        .w(px(width as f32 * scale))
        .h(px(height as f32 * scale))
        .object_fit(ObjectFit::Fill);
    let ring = div()
        .absolute()
        .left(px(-side / 2.))
        .top(px(-side / 2.))
        .size(px(side * 2.))
        .rounded_full()
        .border(px(side / 2.))
        .border_color(theme.background);
    let window = div()
        .id("settings/photo/picture")
        .relative()
        .size(px(side))
        .overflow_hidden()
        .bg(theme.surface)
        .child(picture)
        .child(ring);
    let shrunk = FRAME / side.max(1.);
    let dragged = cx.listener(move |v: &mut Settings, by: &(Pixels, Pixels), _, cx| {
        v.drag_photo((by.0 * shrunk, by.1 * shrunk), cx)
    });
    let step = design::space::SM.to_pixels(cx.rem_size());
    let stepped = cx.listener(move |v: &mut Settings, event: &KeyDownEvent, _, cx| {
        let none = px(0.);
        let by = match event.keystroke.key.as_str() {
            "left" => (step, none),
            "right" => (-step, none),
            "up" => (none, step),
            "down" => (none, -step),
            _ => return,
        };
        v.drag_photo(by, cx)
    });
    let pinched =
        cx.listener(|v: &mut Settings, event: &PinchEvent, _, cx| v.pinch_photo(event.delta, cx));
    let busy = view.change_photo.busy();
    div()
        .id("settings/photo/pinch")
        .when(!busy, |frame| frame.on_pinch(pinched))
        .child(
            resize_handle("settings/photo/frame", window)
                .on_drag(dragged)
                .cursor(CursorStyle::OpenHand)
                .role(Role::Group)
                .aria_label(words::PHOTO_FRAME)
                .aria_description(words::PHOTO_BY_KEYS)
                .focusable()
                .tab_stop(true)
                .on_key_down(stepped),
        )
}

fn zoom(
    size: (u32, u32),
    crop: Crop,
    root: Pixels,
    cx: &mut Context<Settings>,
    theme: &Theme,
) -> Option<impl IntoElement> {
    let most = Crop::most(size);
    if most <= 1. {
        return None;
    }
    let (thumb_side, step) = (
        design::space::BLOCK.to_pixels(root),
        design::space::SM.to_pixels(root),
    );
    let side = shared::side(FRAME, cx);
    let travel = (side - f32::from(thumb_side)).max(1.);
    let at = crop.zoom.ln() / most.ln();
    let slid = cx.listener(move |v: &mut Settings, delta: &(Pixels, Pixels), _, cx| {
        v.slide_zoom(f32::from(delta.0), travel, cx)
    });
    let stepped = cx.listener(move |v: &mut Settings, event: &KeyDownEvent, _, cx| {
        let by = match event.keystroke.key.as_str() {
            "left" | "down" => -step,
            "right" | "up" => step,
            _ => return,
        };
        v.slide_zoom(f32::from(by), travel, cx)
    });
    let turns = |by: Pixels| {
        let turned =
            cx.listener(move |v: &mut Settings, _: &(), _, cx| v.slide_zoom(by.into(), travel, cx));
        move |_: Option<&ActionData>, window: &mut Window, app: &mut App| turned(&(), window, app)
    };
    let thumb = resize_handle(
        "settings/photo/zoom",
        div()
            .size(thumb_side)
            .rounded_full()
            .bg(theme.foreground)
            .border_2()
            .border_color(theme.background),
    )
    .on_drag(slid)
    .cursor(CursorStyle::ResizeLeftRight)
    .role(Role::Slider)
    .aria_label(words::ZOOM)
    .aria_orientation(view::design::Orientation::Horizontal)
    .aria_value(words::zoomed(crop.zoom))
    .aria_numeric_value(f64::from(crop.zoom))
    .aria_min_numeric_value(1.)
    .aria_max_numeric_value(f64::from(most))
    .on_a11y_action(Action::Increment, turns(step))
    .on_a11y_action(Action::Decrement, turns(-step))
    .focusable()
    .tab_stop(true)
    .on_key_down(stepped);
    let half = f32::from(thumb_side) / 2.;
    Some(
        div()
            .id("settings/photo/track")
            .relative()
            .w(px(side))
            .h(thumb_side)
            .child(
                div()
                    .absolute()
                    .left(px(half))
                    .right(px(half))
                    .top(px(half) - design::space::HAIR.to_pixels(root) / 2.)
                    .h(design::space::HAIR)
                    .bg(theme.border_strong),
            )
            .child(div().absolute().top_0().left(px(at * travel)).child(thumb)),
    )
}
