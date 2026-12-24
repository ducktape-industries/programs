//! Shared message thumbnails and the gallery overlay: pictures fitted and zoomed on a ground of
//! their own colours, following a finger from one to the next, and videos played.
use super::ground;
use crate::attach::gallery::{
    Action, Direction, Draw, Gallery, PicturePlace, Step, opens_in_place,
};
use crate::attach::{Place, Tile};
use crate::composer::attachments::is_on_its_way;
use crate::copy_picture::Holder;
use crate::{Conversation, words};
use conversations_contract::message::Attachment;
use view::design::Ladder;
use view::motion::{Curve, Enter, Motion, Pose, Timing};
use view::prelude::*;
use view::wire::FullBleed;
use view::wire::gpui::StyleRefinement;
use view::wire::interactivity::TouchPhase;
use view::{Div, FontWeight};

const THUMBNAIL_HEIGHT: Pixels = px(180.);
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

pub(crate) fn thumbnail() -> (f32, f32) {
    (f32::from(super::FILE_W) / 2., f32::from(THUMBNAIL_HEIGHT))
}

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    files: &[&Attachment],
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let theme = *theme;
    let all: Vec<_> = files.iter().map(|file| (*file).clone()).collect();
    let touch = ladder.touch;
    let rows = files
        .chunks(2)
        .enumerate()
        .map(|(row, files)| {
            let cells = files
                .iter()
                .enumerate()
                .map(|(column, file)| {
                    let selected = row * 2 + column;
                    let opens = chat.opens(&all, selected, touch);
                    let key = format!("{id}/{selected}");
                    let named = |status: String| {
                        div()
                            .flex()
                            .flex_col()
                            .child(file.name.clone())
                            .child(status)
                            .into_any_element()
                    };
                    let shown = chat.files().tile(file);
                    let content = match shown {
                        Tile::Picture(picture) => super::standing(
                            chat,
                            format!("{key}/picture"),
                            PicturePlace {
                                files: &id,
                                at: selected,
                            },
                            &picture,
                            thumbnail(),
                            file.name.clone(),
                            theme,
                        )
                        .into_any_element(),
                        Tile::Video(poster) => {
                            let file_key = (file.path.clone(), file.snapshot);
                            let heard = cx.listener(
                                move |chat: &mut Conversation, state: &MediaState, _, cx| {
                                    chat.files_held().update(cx, |files, cx| {
                                        files.video_state(&file_key, Place::Card, state, cx)
                                    })
                                },
                            );
                            let still = view::video(
                                ElementId::Name(format!("{key}/poster").into()),
                                poster,
                            )
                            .paused(true)
                            .on_state(heard)
                            .size_full();
                            div()
                                .relative()
                                .size_full()
                                .child(still)
                                .child(played(ladder, &theme))
                                .into_any_element()
                        }
                        Tile::Opening => div()
                            .flex()
                            .flex_col()
                            .child(file.name.clone())
                            .child(design::spinner_after(
                                div().id("opening").child(words::OPENING),
                                words::OPENING,
                                &theme,
                            ))
                            .into_any_element(),
                        Tile::Missing => named(words::FILE_MISSING.to_owned()),
                        Tile::Failed => named(words::FILE_FAILED.to_owned()),
                        Tile::NoPicture => named(words::size(file.size)),
                    };
                    let (from, files) = (id.clone(), all.clone());
                    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
                        chat.see(from.clone(), files.clone(), selected, touch, cx)
                    });
                    let picture_key = (file.path.clone(), file.snapshot);
                    let tile = div()
                        .id(key)
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(THUMBNAIL_HEIGHT)
                        .bg(theme.surface)
                        .overflow_hidden()
                        .role(Role::Button)
                        .aria_label(words::open(&file.name))
                        .focusable()
                        .focus_visible(|style| style.border_2().border_color(theme.accent))
                        .when(!opens, |tile| tile.aria_busy(true))
                        .when(opens, |tile| tile.consumes_click().on_click(open))
                        .child(content);
                    match holder {
                        Some(holder) => crate::copy_picture::opens_its_menu(
                            tile,
                            picture_key,
                            holder,
                            touch,
                            cx,
                        )
                        .into_any_element(),
                        None => tile.into_any_element(),
                    }
                })
                .collect::<Vec<_>>();
            div()
                .flex()
                .gap(design::space::XXS)
                .children(cells)
                .into_any_element()
        })
        .collect::<Vec<_>>();
    div()
        .id(id)
        .w_full()
        .max_w(super::FILE_W)
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children(rows)
        .into_any_element()
}

fn played(ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(design::icon("circle-play", ladder.icon).text_color(theme.foreground))
}

fn video(
    chat: &Conversation,
    file: &Attachment,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = (file.path.clone(), file.snapshot);
    let files = chat.files();
    let watched = files.watching_at(&key, Place::Gallery);
    let poster = match watched {
        Some(_) => None,
        None => files.poster(file, Place::Gallery),
    };
    let Some(watching) = watched.or(poster.as_ref()) else {
        let id = "chat-gallery/file".into();
        return super::view(chat, id, file, None, Place::Gallery, cx, theme, ladder);
    };
    let heard = {
        let key = key.clone();
        cx.listener(move |chat: &mut Conversation, state: &MediaState, _, cx| {
            chat.files_held().update(cx, |files, cx| {
                files.video_state(&key, Place::Gallery, state, cx)
            })
        })
    };
    let press = {
        let file = file.clone();
        let touch = ladder.touch;
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            let watched = chat.files().watching_at(&key, Place::Gallery).is_some();
            match (touch, watched) {
                (true, _) => chat.preview_gallery(vec![file.clone()], 0, cx),
                (false, true) => chat
                    .files_held()
                    .update(cx, |files, cx| files.pause_or_resume_video(cx)),
                (false, false) => chat
                    .files_held()
                    .update(cx, |files, cx| files.watch_video(&file, Place::Gallery, cx)),
            }
        })
    };
    let (piece, said) = match (watched.is_some(), watching.paused) {
        (false, _) => ("chat-gallery/poster", words::PLAY),
        (true, true) => ("chat-gallery/video", words::PLAY),
        (true, false) => ("chat-gallery/video", words::PAUSE),
    };
    let screen = view::video(ElementId::Name(piece.into()), watching.file.clone())
        .paused(watching.paused)
        .on_state(heard)
        .size_full();
    div()
        .id("chat-gallery/screen")
        .relative()
        .size_full()
        .role(Role::Button)
        .aria_label(said)
        .focusable()
        .on_click(press)
        .child(screen)
        .when(watching.paused, |screen| {
            screen.child(played(ladder, theme))
        })
        .into_any_element()
}

struct Tip(&'static str, Theme);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.1.border_strong)
            .bg(self.1.background)
            .text_color(self.1.foreground)
            .text_size(design::text::CAPTION)
            .child(self.0)
    }
}

fn tool(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    enabled: bool,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let theme = *theme;
    let ladder = &design::POINTER;
    div()
        .id(format!("{id}/tip"))
        .tooltip(move |_, cx| cx.new(|_| Tip(label, theme)).into())
        .child(
            design::icon_button(
                id,
                design::icon(glyph, ladder.icon),
                label,
                ladder,
                &theme,
                press,
            )
            .enabled(enabled),
        )
}

fn under(ground: Hsla) -> impl IntoElement + use<> {
    div()
        .id("chat-gallery/under")
        .absolute()
        .inset_0()
        .bg(ground)
        .motion(design::fades_in())
}

fn image(
    draw: &Draw,
    picture: view::Img,
    name: String,
    front: Option<String>,
    theme: Theme,
) -> impl IntoElement + use<> {
    let dx = draw.left;
    let dy = draw.top;
    let label = name.clone();
    let picture = picture
        .object_fit(ObjectFit::Contain)
        .size_full()
        .with_loading(move || div().size_full().bg(theme.surface).into_any_element())
        .with_fallback(move || {
            div()
                .absolute()
                .left(px((-dx).max(0.)))
                .top(px((-dy).max(0.)))
                .child(design::quiet(label.clone(), &theme))
                .into_any_element()
        });
    div()
        .id("chat-gallery/image")
        .absolute()
        .left(px(dx))
        .top(px(dy))
        .w(px(draw.width))
        .h(px(draw.height))
        .when_some(front, |image, place| {
            (image.role(Role::Image).aria_label(name)).motion(opens_in_place(place))
        })
        .child(picture)
}

fn grounds(gallery: &Gallery) -> impl Iterator<Item = AnyElement> + use<> {
    let mut near: Vec<_> = gallery
        .near()
        .map(|at| (at, gallery.ground(at), gallery.covers(at)))
        .collect();
    near.sort_unstable_by_key(|(at, ..)| *at);
    let change = gallery.held().is_none().then_some(TURNS);
    near.into_iter().filter_map(move |(at, ground, covers)| {
        let soaks = Motion {
            enter: Some(Enter {
                pose: Pose {
                    style: Some(StyleRefinement::default().opacity(0.)),
                    ..Default::default()
                },
                timing: TURNS,
                ..Default::default()
            }),
            change: change.clone(),
            ..Default::default()
        };
        let drawn = div()
            .id(format!("chat-gallery/ground/{at}"))
            .absolute()
            .inset_0()
            .bg(ground::soaked(ground)?)
            .opacity(covers)
            .motion(soaks);
        Some(drawn.into_any_element())
    })
}

fn dots(gallery: &Gallery, size: Option<(u32, u32)>, theme: &Theme) -> Option<AnyElement> {
    let files = gallery.files.len();
    let fits = files as f32 * DOTS_APART <= gallery.wide();
    let told = files > 1 && fits;
    if !told {
        return None;
    }
    let top = gallery.below(size)? + DOTS_BELOW - DOT / 2.;
    let dot = |at: usize| {
        let colour = match at == gallery.selected {
            true => theme.foreground,
            false => theme.faint,
        };
        div().size(px(DOT)).rounded_full().bg(colour)
    };
    let row = div()
        .id("chat-gallery/dots")
        .absolute()
        .left_0()
        .top(px(top))
        .w_full()
        .flex()
        .justify_center()
        .gap(px(DOTS_APART - DOT))
        .motion(design::eases(TURNS))
        .children((0..files).map(dot));
    Some(row.into_any_element())
}

fn pages(
    chat: &Conversation,
    gallery: &Gallery,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let settles = gallery.held().is_none();
    let mut drawn = Vec::new();
    for at in gallery.near() {
        let front = at == gallery.selected;
        let left = match (gallery.left(at), front) {
            (Some(left), _) => left,
            (None, true) => 0.,
            (None, false) => continue,
        };
        let page = div()
            .id(format!("chat-gallery/page/{at}"))
            .absolute()
            .top_0()
            .left(px(left))
            .size_full()
            .when(settles, |page| page.motion(design::eases(TURNS)))
            .children(shown(chat, gallery, at, cx, theme, ladder));
        drawn.push(page.into_any_element());
    }
    drawn
}

fn shown(
    chat: &Conversation,
    gallery: &Gallery,
    at: usize,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let file = &gallery.files[at];
    let front = at == gallery.selected;
    if let Some((picture, size)) = chat.pictured(gallery, at) {
        let draw = match front {
            true => gallery.draw(size),
            false => gallery.draw_beside(size),
        };
        let place = front.then(|| gallery.place().name());
        let image = image(&draw?, picture, file.name.clone(), place, *theme);
        return Some(image.into_any_element());
    }
    if chat.files().plays_video(file) {
        return Some(video(chat, file, cx, theme, ladder));
    }
    let id = "chat-gallery/file".into();
    Some(super::view(
        chat,
        id,
        file,
        None,
        Place::Gallery,
        cx,
        theme,
        ladder,
    ))
}

fn stage(
    chat: &Conversation,
    gallery: &Gallery,
    pages: Vec<AnyElement>,
    touch: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let bounds = cx.listener(|chat, bounds: &Bounds<Pixels>, _, cx| {
        chat.picture_action(Action::Bounds(*bounds), cx)
    });
    let pinch = cx.listener(|chat, event: &PinchEvent, _, cx| {
        let action = match TouchPhase::from(event.phase) {
            TouchPhase::Cancelled => Action::Leave,
            _ => Action::Pinch(event.position, event.delta),
        };
        chat.picture_action(action, cx);
    });
    let line = chat
        .layout
        .pixels(design::POINTER.body.line.unwrap_or(design::POINTER.row));
    let wheel = cx.listener(move |chat, event: &ScrollWheelEvent, _, cx| {
        let phase = TouchPhase::from(event.touch_phase);
        let action = if event.modifiers.modified() {
            Action::Leave
        } else {
            let delta = event.delta.pixel_delta(px(line));
            Action::Wheel(phase, delta.x.into(), delta.y.into())
        };
        chat.picture_action(action, cx);
    });
    let press = cx.listener(|chat, event: &MouseDownEvent, _, cx| {
        chat.picture_action(Action::Press(event.position), cx)
    });
    let drag = cx.listener(|chat, event: &MouseMoveEvent, _, cx| {
        let action = match event.pressed_button {
            Some(MouseButton::Left) => Action::Drag(event.position),
            _ => Action::Release,
        };
        chat.picture_action(action, cx);
    });
    let release =
        |chat: &mut Conversation,
         _: &MouseUpEvent,
         _: &mut Window,
         cx: &mut Context<Conversation>| chat.picture_action(Action::Release, cx);
    let hover = cx.listener(|chat, inside: &bool, _, cx| {
        if !inside {
            chat.picture_action(Action::Leave, cx);
        }
    });
    let stage = div()
        .id("chat-gallery/stage")
        .role(Role::Group)
        .aria_label(gallery.file().name.clone())
        .relative()
        .size_full()
        .overflow_hidden()
        .when(!chat.files().host_shrinks_pictures, |stage| {
            stage.child(under(theme.surface_raised))
        })
        .on_scroll_wheel(wheel)
        .on_pinch(pinch)
        .when(!touch, |stage| stage.on_hover(hover))
        .when(gallery.zoomed(), |stage| {
            let cursor = if gallery.dragging() {
                view::CursorStyle::ClosedHand
            } else {
                view::CursorStyle::OpenHand
            };
            stage
                .cursor(cursor)
                .on_mouse_down(MouseButton::Left, press)
                .on_mouse_move(drag)
                .on_mouse_up(MouseButton::Left, cx.listener(release))
                .on_mouse_up_out(MouseButton::Left, cx.listener(release))
        })
        .children(pages);
    sensor("chat-gallery/room", stage)
        .flex_1()
        .min_h_0()
        .w_full()
        .on_bounds(bounds)
}

fn keys(event: &KeyDownEvent) -> Option<Action> {
    let key = &event.keystroke;
    let mut modifiers = key.modifiers;
    let shift = modifiers.shift;
    modifiers.shift = false;
    if modifiers.modified() {
        return None;
    }
    match key.key.as_str() {
        "+" => Some(Action::Grow),
        "=" if shift => Some(Action::Grow),
        _ if shift => None,
        "-" => Some(Action::Shrink),
        "0" => Some(Action::Fit),
        "left" => Some(Action::Arrow(Direction::Left, event.is_held)),
        "right" => Some(Action::Arrow(Direction::Right, event.is_held)),
        "up" => Some(Action::Arrow(Direction::Up, event.is_held)),
        "down" => Some(Action::Arrow(Direction::Down, event.is_held)),
        _ => None,
    }
}

fn touch_head(
    chat: &Conversation,
    gallery: &Gallery,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let file = gallery.file();
    let files = gallery.files.len();
    let held = (chat.files().shown(file)).is_some_and(|shown| shown.chunks.is_some());
    let name = div()
        .truncate()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(file.name.clone());
    let place = (files > 1).then(|| {
        div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(words::of_files(gallery.selected + 1, files))
    });
    let button = |id, glyph, name, press| {
        design::icon_button(
            id,
            design::icon(glyph, ladder.icon),
            name,
            ladder,
            theme,
            press,
        )
    };
    let save = saves(file, cx);
    let close = closes(cx);
    div()
        .w_full()
        .h(ladder.header)
        .flex_none()
        .flex()
        .items_center()
        .pl(design::space::BLOCK)
        .pr(design::space::XS)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(name)
                .children(place),
        )
        .child(button("chat-gallery/save", "download", words::SAVE, save).enabled(held))
        .child(button(
            "chat-gallery/close",
            "x",
            words::CLOSE_GALLERY,
            close,
        ))
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn saves(file: &Attachment, cx: &mut Context<Conversation>) -> Press {
    let file = file.clone();
    Box::new(cx.listener(move |chat, _: &ClickEvent, _, cx| chat.save_file(&file, cx)))
}

fn closes(cx: &mut Context<Conversation>) -> Press {
    Box::new(cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.enlarge(None);
        cx.notify();
    }))
}

pub(crate) fn whole(
    chat: &Conversation,
    gallery: &Gallery,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let soaks = chat.files().host_shrinks_pictures;
    let theme = &match soaks {
        true => ground::over_it(),
        false => *theme,
    };
    let file = gallery.file();
    let touch = ladder.touch;
    let size = chat
        .pictured(gallery, gallery.selected)
        .map(|(_, size)| size);
    let pages = pages(chat, gallery, cx, theme, ladder);
    let stage = stage(chat, gallery, pages, touch, cx, theme);
    let key = cx.listener(|chat, event: &KeyDownEvent, _, cx| {
        if let Some(action) = keys(event) {
            chat.picture_action(action, cx);
        }
    });
    let whole = div()
        .id("chat-gallery")
        .role(Role::Group)
        .aria_label(file.name.clone())
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .focusable()
        .on_key_down(key)
        .consumes_keys([
            "left", "right", "up", "down", "+", "shift-+", "shift-=", "-", "0",
        ])
        .when(soaks, |whole| {
            whole
                .full_bleed(FullBleed { dark: true })
                .text_color(theme.foreground)
                .child(under(ground::plain()))
                .children(grounds(gallery))
        });
    let whole = match touch {
        true => whole
            .child(touch_head(chat, gallery, cx, theme, ladder))
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(stage)
                    .child(div().flex_none().h(ladder.header))
                    .children(dots(gallery, size, theme)),
            ),
        false => whole
            .child(head(gallery, cx, theme))
            .child(stage)
            .child(foot(chat, gallery, size, cx, theme, ladder)),
    };
    whole.into_any_element()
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

fn acts(action: Action, cx: &mut Context<Conversation>) -> Press {
    Box::new(cx.listener(move |chat, _: &ClickEvent, _, cx| chat.picture_action(action, cx)))
}

fn head(gallery: &Gallery, cx: &mut Context<Conversation>, theme: &Theme) -> Div {
    let files = gallery.files.len();
    let steps = (files > 1).then(|| {
        [
            tool(
                "chat-gallery/previous",
                "chevron-left",
                words::PREVIOUS_FILE,
                gallery.can_step(Step::Previous),
                theme,
                acts(Action::Select(Step::Previous), cx),
            )
            .into_any_element(),
            div()
                .child(format!("{} / {}", gallery.selected + 1, files))
                .into_any_element(),
            tool(
                "chat-gallery/next",
                "chevron-right",
                words::NEXT_FILE,
                gallery.can_step(Step::Next),
                theme,
                acts(Action::Select(Step::Next), cx),
            )
            .into_any_element(),
            div().flex_1().into_any_element(),
        ]
    });
    let name = gallery.file().name.clone();
    bar()
        .child(div().flex_1().min_w_0().truncate().child(name))
        .children(steps.into_iter().flatten())
        .child(tool(
            "chat-gallery/close",
            "x",
            words::CLOSE_GALLERY,
            true,
            theme,
            closes(cx),
        ))
}

fn foot(
    chat: &Conversation,
    gallery: &Gallery,
    size: Option<(u32, u32)>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let file = gallery.file();
    let draw = size.and_then(|size| gallery.draw(size));
    let held = (chat.files().shown(file)).is_some_and(|shown| shown.chunks.is_some());
    let scale = draw.as_ref().map(|draw| {
        let factor = format!("{:.2}", draw.factor);
        format!("{}×", factor.trim_end_matches('0').trim_end_matches('.'))
    });
    let zoom = size.is_some().then(|| {
        div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(tool(
                "chat-gallery/shrink",
                "minus",
                words::ZOOM_OUT,
                gallery.zoomed(),
                theme,
                acts(Action::Shrink, cx),
            ))
            .child(div().children(scale))
            .child(tool(
                "chat-gallery/grow",
                "plus",
                words::ZOOM_IN,
                draw.is_some(),
                theme,
                acts(Action::Grow, cx),
            ))
            .child(
                super::button(
                    "chat-gallery/fit",
                    words::FIT,
                    ladder,
                    theme,
                    acts(Action::Fit, cx),
                )
                .enabled(gallery.zoomed()),
            )
    });
    let is_in_files = !is_on_its_way(file);
    let open = (gallery.files.len() == 1 && is_in_files).then(|| {
        let path = file.path.clone();
        let open = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_in_files(&path, cx));
        super::button(
            "chat-picture/open",
            words::OPEN_IN_FILES,
            ladder,
            theme,
            open,
        )
    });
    bar()
        .flex_wrap()
        .children(zoom)
        .child(div().flex_1())
        .child(
            super::button(
                "chat-gallery/save",
                words::SAVE,
                ladder,
                theme,
                saves(file, cx),
            )
            .enabled(held),
        )
        .children(open)
}
