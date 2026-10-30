//! One message: a service line, or a bubble with its quote, media, words, time and reactions.
use super::{clock, face};
use crate::Telegram;
use crate::chats::Peer;
use crate::files::Fetch;
use crate::history::{History, Media, Message, Picture, Reaction, Service};
use crate::words;
use view::prelude::*;
use view::{Div, FontWeight, ObjectFit, Stateful};

const WIDEST: f32 = 440.;
const PHONE_WIDEST: f32 = 290.;
const PHOTO_WIDTH: f32 = 300.;
const PHONE_PHOTO_WIDTH: f32 = 260.;
const STICKER: f32 = 160.;
const PHONE_STICKER: f32 = 140.;
const SENDER_PHOTO: f32 = 30.;
const SENDER_GUTTER: f32 = 38.;
const WAVE_BARS: usize = 34;

/// Where a message sits in its sender's run, and whether the chat names each sender.
#[derive(Clone, Copy)]
pub(super) struct Run {
    pub(super) group: bool,
    pub(super) first: bool,
    pub(super) last: bool,
}

pub(super) fn line(
    view: &Telegram,
    history: &History,
    message: &Message,
    run: Run,
    narrow: bool,
    touch: bool,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let theme = &theme;
    let ladder = design::ladder(touch);
    let id = format!("message-{}", message.id);
    if let Some(service) = &message.service {
        return div()
            .id(id)
            .flex()
            .justify_center()
            .items_center()
            .gap(design::space::XS)
            .py(design::space::SM)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .children(
                matches!(service, Service::Added(_) | Service::Joined)
                    .then(|| design::icon("user-plus", ladder.icon_row)),
            )
            .child(service_words(view, message.sender, service));
    }
    let mine = message.out;
    let column = div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .when(mine, |column| column.items_end())
        .when(!mine, |column| column.items_start())
        .child(bubble(view, history, message, run, narrow, touch, cx))
        .children(
            (!message.reactions.is_empty())
                .then(|| reactions(message.id, &message.reactions, &ladder, theme)),
        );
    let line = div().id(id).flex().items_end().gap(design::space::SM);
    let names_senders = run.group && !mine;
    match (mine, names_senders) {
        (true, _) => line.justify_end().child(column),
        (false, false) => line.child(column),
        (false, true) => {
            let photo = match run.last {
                true => face(
                    view,
                    message.sender,
                    px(SENDER_PHOTO),
                    theme.background,
                    theme,
                ),
                false => div().w(px(SENDER_PHOTO)),
            };
            line.child(div().w(px(SENDER_GUTTER - 8.)).flex_none().child(photo))
                .child(column)
        }
    }
}

fn bubble(
    view: &Telegram,
    history: &History,
    message: &Message,
    run: Run,
    narrow: bool,
    touch: bool,
    cx: &mut Context<Telegram>,
) -> Div {
    let theme = *cx.global::<Theme>();
    let theme = &theme;
    let mine = message.out;
    let widest = match narrow {
        true => PHONE_WIDEST,
        false => WIDEST,
    };
    let ladder = design::ladder(touch);
    let (ground, ink, quiet, edge) = match mine {
        true => (
            theme.primary,
            theme.primary_foreground,
            theme.faint,
            theme.faint,
        ),
        false => (
            theme.surface,
            theme.foreground,
            theme.muted,
            theme.border_strong,
        ),
    };
    let shape = div()
        .max_w(px(widest))
        .bg(ground)
        .text_color(ink)
        .text_type(ladder.body)
        .overflow_hidden()
        .flex()
        .flex_col();
    let name = (run.group && !mine && run.first).then(|| {
        div()
            .text_type(ladder.caption)
            .font_weight(FontWeight::MEDIUM)
            .child(
                message
                    .author
                    .clone()
                    .unwrap_or_else(|| view.peer_name(message.sender)),
            )
    });
    let forwarded = message.forward.as_ref().map(|forward| {
        let from = forward
            .from
            .map(|peer| view.peer_name(peer))
            .or_else(|| forward.name.clone())
            .unwrap_or_default();
        div()
            .text_type(ladder.caption)
            .text_color(quiet)
            .child(words::forwarded(&from))
    });
    let sender = (name.is_some() || forwarded.is_some())
        .then(|| div().flex().flex_col().children(name).children(forwarded));
    let thread_root = history.comments.and(history.topic);
    let quote = message
        .reply_to
        .as_ref()
        .filter(|reply| Some(reply.id) != thread_root)
        .map(|reply| {
            let quoted = reply.id;
            div()
                .id(format!("quote-{}", message.id))
                .min_w_0()
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(words::GO_TO_QUOTED)
                .focusable()
                .on_click(
                    cx.listener(move |view: &mut Telegram, _: &ClickEvent, _, cx| {
                        view.jump_to(quoted, cx)
                    }),
                )
                .child(quote(
                    view,
                    history,
                    reply.id,
                    reply.quote.as_deref(),
                    edge,
                    quiet,
                    &ladder,
                ))
        });
    let comments = comments_bar(view, message, ground, edge, &ladder, theme, cx);
    let time = || stamp(view, history, message, quiet, &ladder);
    let body = div()
        .px(design::space::LG)
        .py(design::space::SM)
        .flex()
        .flex_col()
        .gap(design::space::XXS);
    let drawn = match &message.media {
        Some(Media::Photo(picture)) => {
            let photo_width = match narrow {
                true => PHONE_PHOTO_WIDTH,
                false => PHOTO_WIDTH,
            };
            let picture = photo(
                view,
                message.id,
                picture,
                photo_width,
                theme.surface_raised,
                cx,
            );
            match message.text.is_empty() {
                false => shape.w(px(photo_width)).child(picture).child(
                    body.children(sender)
                        .children(quote)
                        .child(words_and_time(message.text.clone(), time())),
                ),
                true => {
                    let above = (sender.is_some() || quote.is_some())
                        .then(|| body.children(sender).children(quote));
                    shape.children(above).child(
                        div()
                            .relative()
                            .child(picture)
                            .child(div().absolute().right(px(8.)).bottom(px(6.)).child(time())),
                    )
                }
            }
        }
        Some(Media::File { name, size }) => shape.child(
            body.children(sender)
                .children(quote)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(design::space::LG)
                        .child(
                            div()
                                .flex_none()
                                .p(design::space::SM)
                                .bg(theme.background)
                                .text_color(theme.muted)
                                .flex()
                                .child(design::icon("file-text", ladder.icon)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(name.clone()),
                                )
                                .child(
                                    div()
                                        .text_type(ladder.caption)
                                        .text_color(quiet)
                                        .child(words::bytes(*size)),
                                ),
                        ),
                )
                .children((!message.text.is_empty()).then(|| div().child(message.text.clone())))
                .child(div().flex().justify_end().child(time())),
        ),
        Some(Media::Voice {
            seconds,
            wave,
            unplayed,
        }) => shape.child(
            body.children(sender).children(quote).child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::LG)
                    .child(
                        div()
                            .size(ladder.control)
                            .flex_none()
                            .bg(ink)
                            .text_color(ground)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(design::icon("play", ladder.icon)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(waveform(wave, ink.opacity(0.55)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(24.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .text_type(ladder.caption)
                                            .text_color(quiet)
                                            .child(words::duration(*seconds))
                                            .when(*unplayed, |line| {
                                                line.child(
                                                    div().size(px(5.)).rounded_full().bg(quiet),
                                                )
                                            }),
                                    )
                                    .child(time()),
                            ),
                    ),
            ),
        ),
        Some(Media::Link {
            site,
            title,
            description,
        }) => shape.child(
            body.children(sender)
                .children(quote)
                .child(div().child(message.text.clone()))
                .child(
                    div()
                        .flex()
                        .gap(design::space::SM)
                        .child(div().w(px(2.)).flex_none().bg(edge))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .text_type(ladder.caption)
                                .child(div().font_weight(FontWeight::MEDIUM).child(site.clone()))
                                .children((!title.is_empty()).then(|| {
                                    div().font_weight(FontWeight::MEDIUM).child(title.clone())
                                }))
                                .children((!description.is_empty()).then(|| {
                                    div()
                                        .text_color(quiet)
                                        .line_clamp(3)
                                        .text_ellipsis()
                                        .child(description.clone())
                                })),
                        ),
                )
                .child(div().flex().justify_end().child(time())),
        ),
        Some(Media::Other(kind)) => {
            let text = match message.text.is_empty() {
                true => words::capitalised(kind),
                false => format!("{}\n{}", words::capitalised(kind), message.text),
            };
            shape.child(
                body.children(sender)
                    .children(quote)
                    .child(words_and_time(text, time())),
            )
        }
        Some(Media::Sticker(sticker)) => {
            let side = match narrow {
                true => PHONE_STICKER,
                false => STICKER,
            };
            let time = stamp(view, history, message, theme.muted, &ladder);
            let above = (sender.is_some() || quote.is_some())
                .then(|| shape.child(body.children(sender).children(quote)));
            div()
                .flex()
                .flex_col()
                .when(mine, |column| column.items_end())
                .when(!mine, |column| column.items_start())
                .gap(design::space::XXS)
                .children(above)
                .child(super::stickers::drawn(view, sticker, sticker.whole(), side))
                .child(div().px(design::space::XS).bg(theme.surface).child(time))
        }
        None => shape.child(
            body.children(sender)
                .children(quote)
                .child(words_and_time(message.text.clone(), time())),
        ),
    };
    drawn.children(comments)
}

fn comments_bar(
    view: &Telegram,
    message: &Message,
    ground: Hsla,
    edge: Hsla,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<Stateful<Div>> {
    let comments = message.comments.as_ref()?;
    let post = message.id;
    let label = words::comments(comments.count);
    Some(
        div()
            .id(format!("comments-{post}"))
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::LG)
            .py(design::space::SM)
            .border_t_1()
            .border_color(edge)
            .text_type(ladder.caption)
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(label.clone())
            .focusable()
            .on_click(
                cx.listener(move |view: &mut Telegram, _: &ClickEvent, _, cx| {
                    view.open_comments(post, cx)
                }),
            )
            .children(
                comments
                    .repliers
                    .iter()
                    .map(|peer| face(view, *peer, ladder.avatar_inline, ground, theme)),
            )
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(design::icon("chevron-right", ladder.icon_row)),
    )
}

fn words_and_time(text: String, stamp: Div) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_end()
        .child(div().flex_auto().min_w_0().child(text))
        .child(stamp.ml(design::space::LG))
}

fn stamp(
    view: &Telegram,
    history: &History,
    message: &Message,
    quiet: Hsla,
    ladder: &design::Ladder,
) -> Div {
    let read_outbox = view
        .chats
        .dialogs
        .iter()
        .find(|dialog| dialog.peer == history.peer)
        .map_or(0, |dialog| dialog.state.read_outbox);
    let ticks = message.out.then_some(match message.id <= read_outbox {
        true => "check-check",
        false => "check",
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .font_family(design::fonts::FAMILY_MONO)
        .text_size(design::text::MONO)
        .text_color(quiet)
        .when(message.edited, |line| line.child(words::EDITED))
        .child(clock(message.date))
        .children(ticks.map(|ticks| design::icon(ticks, ladder.icon_row)))
}

fn quote(
    view: &Telegram,
    history: &History,
    id: i32,
    quoted: Option<&str>,
    edge: Hsla,
    quiet: Hsla,
    ladder: &design::Ladder,
) -> Div {
    let original = history.messages.get(&id);
    let name = original.map_or(words::REPLY.to_owned(), |original| match original.out {
        true => words::YOU.to_owned(),
        false => view.peer_name(original.sender),
    });
    let text = quoted
        .map(str::to_owned)
        .or_else(|| original.map(|original| super::list::gist(view, original).1))
        .unwrap_or_default();
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .pl(design::space::SM)
        .border_l_2()
        .border_color(edge)
        .text_type(ladder.caption)
        .child(div().font_weight(FontWeight::MEDIUM).child(name))
        .child(div().truncate().text_color(quiet).child(text))
}

fn photo(
    view: &Telegram,
    message: i32,
    picture: &Picture,
    width: f32,
    ground: Hsla,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let height = (width * picture.height.max(1) as f32 / picture.width.max(1) as f32)
        .clamp(width * 0.5, width * 1.25);
    let open = {
        let picture = picture.clone();
        cx.listener(move |view: &mut Telegram, _: &ClickEvent, _, cx| {
            view.enlarge(picture.clone(), cx)
        })
    };
    let frame = div()
        .id(format!("photo-{message}"))
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(words::OPEN_PHOTO)
        .focusable()
        .on_click(open)
        .w(px(width))
        .h(px(height))
        .flex_none()
        .overflow_hidden()
        .bg(ground);
    match view.picture(picture.id) {
        Some(Fetch::Ready(image)) => {
            frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover))
        }
        _ => frame,
    }
}

fn waveform(wave: &[u8], ink: Hsla) -> Div {
    let levels = levels(wave, WAVE_BARS);
    div().h(px(26.)).flex().items_center().gap(px(2.)).children(
        levels
            .into_iter()
            .map(|level| div().w(px(3.)).h(px(4. + 22. * level)).bg(ink)),
    )
}

pub(crate) fn levels(wave: &[u8], bars: usize) -> Vec<f32> {
    let samples = wave.len() * 8 / 5;
    if samples == 0 {
        return vec![0.2; bars];
    }
    let sample = |index: usize| {
        let bit = index * 5;
        let byte = bit / 8;
        let pair =
            u16::from(wave[byte]) | wave.get(byte + 1).map_or(0, |next| u16::from(*next) << 8);
        ((pair >> (bit % 8)) & 0x1f) as f32 / 31.
    };
    (0..bars).map(|bar| sample(bar * samples / bars)).collect()
}

fn reactions(message: i32, reactions: &[Reaction], ladder: &design::Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .gap(design::space::XXS)
        .children(reactions.iter().map(|reaction| {
            let (ink, ground) = match reaction.mine {
                true => (theme.foreground, theme.surface_raised),
                false => (theme.muted, theme.surface),
            };
            let count = design::grouped(reaction.count.max(0) as u64);
            design::badge(
                format!("reaction-{message}-{}", reaction.emoji),
                format!("{} {count}", reaction.emoji),
                ladder,
                ink,
                ground,
            )
        }))
}

pub(crate) fn service_words(view: &Telegram, by: Peer, service: &Service) -> String {
    let actor = view.peer_name(by);
    match service {
        Service::Added(people) => {
            let names: Vec<String> = people
                .iter()
                .map(|person| view.peer_name(*person))
                .collect();
            let joined_by_themselves = people.as_slice() == [by];
            match joined_by_themselves {
                true => words::joined(&actor),
                false => words::added(&actor, &names.join(", ")),
            }
        }
        Service::Removed(person) => match *person == by {
            true => words::left(&actor),
            false => words::removed(&actor, &view.peer_name(*person)),
        },
        Service::Joined => words::joined(&actor),
        Service::Created(title) => words::created(&actor, title),
        Service::Renamed(title) => words::renamed(&actor, title),
        Service::Pinned => words::pinned(&actor),
        Service::TopicRenamed(title) => words::topic_renamed(&actor, title),
        Service::TopicClosed => words::topic_closed(&actor),
        Service::TopicReopened => words::topic_reopened(&actor),
        Service::TopicIcon => words::topic_icon(&actor),
        Service::Other => words::SERVICE.into(),
    }
}
