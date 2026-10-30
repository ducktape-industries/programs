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
const ROUND: f32 = 18.;
const JOINED: f32 = 6.;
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
    theme: &Theme,
) -> Stateful<Div> {
    let id = format!("message-{}", message.id);
    if let Some(service) = &message.service {
        return div()
            .id(id)
            .flex()
            .justify_center()
            .items_center()
            .gap(px(6.))
            .py(px(6.))
            .text_size(px(13.))
            .text_color(theme.muted)
            .children(
                matches!(service, Service::Added(_) | Service::Joined)
                    .then(|| design::icon("user-plus", design::rem(14.))),
            )
            .child(service_words(view, message.sender, service));
    }
    let mine = message.out;
    let column = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .when(mine, |column| column.items_end())
        .when(!mine, |column| column.items_start())
        .child(bubble(view, history, message, run, narrow, touch, theme))
        .children((!message.reactions.is_empty()).then(|| reactions(&message.reactions, theme)));
    let line = div().id(id).flex().items_end().gap(px(8.));
    let names_senders = run.group && !mine;
    match (mine, names_senders) {
        (true, _) => line.justify_end().child(column),
        (false, false) => line.child(column),
        (false, true) => {
            let photo = match run.last {
                true => face(view, message.sender, SENDER_PHOTO, theme.background, theme),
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
    theme: &Theme,
) -> Div {
    let mine = message.out;
    let widest = match narrow {
        true => PHONE_WIDEST,
        false => WIDEST,
    };
    let (ground, ink, quiet) = match mine {
        true => (
            theme.foreground,
            theme.background,
            theme.background.opacity(0.62),
        ),
        false => (theme.surface, theme.foreground, theme.muted),
    };
    let corner = |joined: bool| match joined {
        true => px(JOINED),
        false => px(ROUND),
    };
    let text_size = match touch {
        true => px(16.),
        false => px(14.5),
    };
    let shape = div()
        .max_w(px(widest))
        .bg(ground)
        .text_color(ink)
        .text_size(text_size)
        .line_height(px(21.))
        .overflow_hidden()
        .flex()
        .flex_col();
    let shape = match mine {
        true => shape
            .rounded_tl(px(ROUND))
            .rounded_bl(px(ROUND))
            .rounded_tr(corner(!run.first))
            .rounded_br(corner(!run.last)),
        false => shape
            .rounded_tr(px(ROUND))
            .rounded_br(px(ROUND))
            .rounded_tl(corner(!run.first))
            .rounded_bl(corner(!run.last)),
    };
    let sender = (run.group && !mine && run.first).then(|| {
        div()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                message
                    .author
                    .clone()
                    .unwrap_or_else(|| view.peer_name(message.sender)),
            )
    });
    let quote = message
        .reply_to
        .as_ref()
        .map(|reply| quote(view, history, reply.id, reply.quote.as_deref(), mine, theme));
    let time = || stamp(view, history, message, quiet);
    let body = div()
        .px(px(14.))
        .pt(px(9.))
        .pb(px(8.))
        .flex()
        .flex_col()
        .gap(px(4.));
    match &message.media {
        Some(Media::Photo(picture)) => {
            let photo_width = match narrow {
                true => PHONE_PHOTO_WIDTH,
                false => PHOTO_WIDTH,
            };
            let picture = photo(view, picture, photo_width);
            match message.text.is_empty() {
                false => shape.w(px(photo_width)).child(picture).child(
                    body.children(sender)
                        .children(quote)
                        .child(words_and_time(message.text.clone(), time())),
                ),
                true => shape.child(
                    div()
                        .relative()
                        .child(picture)
                        .child(div().absolute().right(px(8.)).bottom(px(6.)).child(time())),
                ),
            }
        }
        Some(Media::File { name, size }) => shape.child(
            body.children(sender)
                .children(quote)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .pr(px(8.))
                        .child(
                            div()
                                .size(px(44.))
                                .flex_none()
                                .rounded(px(12.))
                                .bg(ink)
                                .text_color(ground)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(design::icon("file-text", design::rem(20.))),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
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
                    .gap(px(12.))
                    .child(
                        div()
                            .size(px(44.))
                            .flex_none()
                            .rounded_full()
                            .bg(ink)
                            .text_color(ground)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(design::icon("play", design::rem(18.))),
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
                                            .text_size(px(12.))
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
                        .gap(px(10.))
                        .child(div().w(px(2.)).flex_none().bg(ink))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .text_size(px(13.))
                                .line_height(px(18.))
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(site.clone()))
                                .children((!title.is_empty()).then(|| {
                                    div().font_weight(FontWeight::SEMIBOLD).child(title.clone())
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
        None => shape.child(
            body.children(sender)
                .children(quote)
                .child(words_and_time(message.text.clone(), time())),
        ),
    }
}

fn words_and_time(text: String, stamp: Div) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_end()
        .child(div().flex_auto().min_w_0().child(text))
        .child(stamp.ml(px(18.)))
}

fn stamp(view: &Telegram, history: &History, message: &Message, quiet: Hsla) -> Div {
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
        .gap(px(3.))
        .text_size(px(11.5))
        .line_height(px(16.))
        .text_color(quiet)
        .when(message.edited, |line| line.child(words::EDITED))
        .child(clock(message.date))
        .children(ticks.map(|ticks| design::icon(ticks, design::rem(13.))))
}

fn quote(
    view: &Telegram,
    history: &History,
    id: i32,
    quoted: Option<&str>,
    mine: bool,
    theme: &Theme,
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
    let (ground, edge) = match mine {
        true => (theme.background.opacity(0.14), theme.background),
        false => (theme.background.opacity(0.7), theme.foreground),
    };
    div()
        .flex()
        .rounded(px(8.))
        .overflow_hidden()
        .bg(ground)
        .child(div().w(px(3.)).flex_none().bg(edge))
        .child(
            div()
                .min_w_0()
                .px(px(10.))
                .py(px(6.))
                .flex()
                .flex_col()
                .text_size(px(13.))
                .line_height(px(18.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                .child(div().truncate().child(text)),
        )
}

fn photo(view: &Telegram, picture: &Picture, width: f32) -> Div {
    let height = (width * picture.height.max(1) as f32 / picture.width.max(1) as f32)
        .clamp(width * 0.5, width * 1.25);
    let frame = div()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .overflow_hidden()
        .bg(view_ground(view));
    match view.picture(picture.id) {
        Some(Fetch::Ready(image)) => {
            frame.child(img(image.clone()).size_full().object_fit(ObjectFit::Cover))
        }
        _ => frame,
    }
}

fn view_ground(_: &Telegram) -> Hsla {
    hsla(0., 0., 0.5, 0.15)
}

fn waveform(wave: &[u8], ink: Hsla) -> Div {
    let levels = levels(wave, WAVE_BARS);
    div()
        .h(px(26.))
        .flex()
        .items_center()
        .gap(px(2.))
        .children(levels.into_iter().map(|level| {
            div()
                .w(px(3.))
                .h(px(4. + 22. * level))
                .rounded_full()
                .bg(ink)
        }))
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

fn reactions(reactions: &[Reaction], theme: &Theme) -> Div {
    div()
        .flex()
        .gap(px(4.))
        .children(reactions.iter().map(|reaction| {
            let (ground, ink) = match reaction.mine {
                true => (theme.foreground, theme.background),
                false => (theme.background, theme.foreground),
            };
            div()
                .h(px(26.))
                .px(px(9.))
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .bg(ground)
                .text_color(ink)
                .flex()
                .items_center()
                .gap(px(5.))
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .child(reaction.emoji.clone())
                .child(design::grouped(reaction.count.max(0) as u64))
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
