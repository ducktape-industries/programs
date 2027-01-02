//! A picture file drawn, the same on a computer and a phone: two buttons or a pinch zoom it, and what
//! its page has no room for is scrolled to, in a window by the pane and on a phone by the picture's room.
//! Under one that moves stands how far it has played.
use super::*;
use crate::state::{Opened, name_of};

const STEP: f32 = 1.5;
const TO_COME_H: Pixels = px(240.);

pub(super) fn picture(view: &Files, file: &Opened, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let Some(picture) = file.picture() else {
        let room = design::placeholder::bar(theme.surface_raised).h(TO_COME_H);
        let room = div().child(room.w_full());
        return design::placeholder::region("files-picture-note", say!(reading_image), room)
            .w_full()
            .into_any_element();
    };
    let own = view.picture.own_width(picture);
    let heard = cx.listener(|view: &mut Files, bounds: &Bounds<Pixels>, _, cx| {
        if view.picture.heard_room(bounds.size.width.into()) {
            cx.notify();
        }
    });
    let pinched = cx.listener(move |view: &mut Files, pinch: &PinchEvent, _, cx| {
        view.zoom_picture(own, 1. + pinch.delta, cx)
    });
    let not_drawn = move || {
        design::quiet(say!(this_image_does_not_draw), &theme)
            .id("files-picture-note")
            .into_any_element()
    };
    let wide = view.picture.drawn(own).map(px);
    let content = file.content();
    let played = content.map(|content| view.video.picture(content));
    let played = played.unwrap_or_default();
    let told = cx.listener(move |view: &mut Files, state: &MediaState, _, cx| {
        if let Some(content) = content {
            view.picture_told(content, state, cx);
        }
    });
    let does = cx.listener(|view: &mut Files, act: &design::PlayAct, _, cx| {
        view.play_picture(act.clone(), cx)
    });
    let line = design::play_line("files-picture-line", "files-picture", &played, does);
    let across = view.picture.drawn(own).or(own);
    let line = line
        .and_then(|line| super::file::how_far(view, line, across.unwrap_or(f32::INFINITY), cx, k));
    let line = line.map(|line| match view.in_a_card {
        true => div()
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .w_full()
            .when_some(across, |under, across| under.w(px(across)).max_w_full())
            .child(line),
        false => div().child(line),
    });
    let drawn = played.of_a_picture("files-picture", img(picture.clone()), told);
    let drawn = match (wide, own) {
        (Some(wide), _) => drawn.w(wide),
        (None, Some(own)) => drawn.w(px(own)).max_w_full(),
        (None, None) => drawn.w_full(),
    };
    let drawn = drawn
        .object_fit(ObjectFit::Contain)
        .role(Role::Image)
        .aria_label(name_of(&file.path).to_owned())
        .with_fallback(not_drawn);
    let room = div()
        .id("files-picture-room")
        .w_full()
        .map(|room| match k.ladder.touch {
            true => room.overflow_x_scroll(),
            false => room.when_some(wide, |room, wide| room.min_w(wide)),
        })
        .on_pinch(pinched)
        .child(drawn);
    let width = sensor("files-picture-width", div().size_full())
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(1.))
        .on_bounds(heard);
    div()
        .w_full()
        .children((!view.in_a_card).then(|| zoom(view, own, cx, k)))
        .child(
            div()
                .relative()
                .w_full()
                .child(room)
                .child(width)
                .children(line),
        )
        .into_any_element()
}

fn zoom(view: &Files, own: Option<f32>, cx: Cx, k: &Kit) -> Div {
    let zoomed = view.picture;
    let out = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
        view.zoom_picture(own, 1. / STEP, cx)
    });
    let inside = cx
        .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.zoom_picture(own, STEP, cx));
    let fit = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.fit_picture(cx));
    let share = zoomed.drawn(own).zip(own);
    let share = share.map(|(drawn, own)| format!("{:.0}%", drawn / own * 100.));
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .pb(design::space::MD)
        .child(
            design::button("files-zoom-out", say!(zoom_out), &k.ladder, &k.theme, out)
                .kind(design::Kind::Outline)
                .enabled(zoomed.shrinks()),
        )
        .child(
            design::button("files-zoom-in", say!(zoom_in), &k.ladder, &k.theme, inside)
                .kind(design::Kind::Outline)
                .enabled(zoomed.grows(own)),
        )
        .child(
            design::button("files-zoom-fit", say!(fit_width), &k.ladder, &k.theme, fit)
                .kind(design::Kind::Outline)
                .enabled(!zoomed.is_fitted()),
        )
        .children(share)
}
