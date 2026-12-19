//! The request's card, as the approved canvas draws it (`/shared/design/approval-link.grida`):
//! the why with Copy link beside it, the badge and caption, the op in an inset box, the verbs.
use view::FontWeight;
use view::design::{Ladder, space};
use view::methods::ClipboardWrite;
use view::prelude::*;

use crate::{Requests, Said, words};

pub(crate) fn card(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let Some(shown) = view.shown() else {
        return div().into_any_element();
    };
    let link = view.link();
    let copy = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| {
        if let Some(link) = link.clone() {
            cx.host().notify::<ClipboardWrite>(link);
            view.copied = view.opened;
            cx.notify();
        }
    });
    let copied = (view.copied.is_some() && view.copied == view.opened).then(|| {
        design::quiet(words::COPIED, theme)
            .id("approval-copied")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .motion(design::appears())
    });
    let copy = design::icon_button(
        "approval-copy",
        design::icon("link", ladder.icon),
        words::COPY_LINK,
        ladder,
        theme,
        copy,
    );
    let copy = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .children(copied)
        .child(copy);
    let why = div()
        .id("approval-why")
        .flex_1()
        .min_w_0()
        .text_size(design::text::SECTION)
        .font_weight(FontWeight::MEDIUM)
        .child(shown.preview.title.clone());
    let badge = (shown.status.as_ref()).map(|status| {
        design::status(
            "approval-badge",
            status.word.clone(),
            tone(status.tone),
            theme,
        )
        .text_type(ladder.caption)
    });
    let caption = words::caption(&shown.preview.caption, !shown.actions.is_empty());
    let standing = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .children(badge)
        .child(div().id("approval-caption").child(caption));
    let head = div()
        .flex()
        .items_start()
        .gap(space::XS)
        .p(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(space::XS)
                .child(why)
                .child(standing),
        )
        .child(copy);
    div()
        .id("approval")
        .w_full()
        .flex()
        .flex_col()
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .child(head)
        .child(op(&shown.said, ladder, theme))
        .children(stopped(view, ladder, theme))
        .children(verbs(view, ladder, theme, cx))
        .into_any_element()
}

fn tone(tone: approvals::Tone) -> design::Tone {
    match tone {
        approvals::Tone::Quiet => design::Tone::Quiet,
        approvals::Tone::Good => design::Tone::Good,
        approvals::Tone::Warning => design::Tone::Warning,
        approvals::Tone::Danger => design::Tone::Danger,
    }
}

fn op(said: &Said, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let lines: Vec<AnyElement> = match said {
        Said::Unread(why) => vec![quiet("approval-op-unread", why.clone(), ladder, theme)],
        Said::Described {
            program: _,
            vote,
            title,
            fields,
        } => {
            let title = div()
                .id("approval-op-title")
                .font_weight(FontWeight::MEDIUM)
                .child(title.clone())
                .into_any_element();
            let vote = (vote.as_deref())
                .map(|role| quiet("approval-op-vote", words::as_vote(role), ladder, theme));
            let facts = fields.iter().enumerate().map(|(n, (label, value))| {
                div()
                    .id(format!("approval-op-field-{n}"))
                    .flex()
                    .gap(space::SM)
                    .text_type(ladder.secondary)
                    .child(div().text_color(theme.muted).child(label.clone()))
                    .child(div().min_w_0().child(value.clone()))
                    .into_any_element()
            });
            std::iter::once(title).chain(vote).chain(facts).collect()
        }
    };
    div()
        .id("approval-op")
        .m(space::BLOCK)
        .px(space::LG)
        .py(space::SM)
        .flex()
        .flex_col()
        .gap(space::XS)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .children(lines)
        .into_any_element()
}

fn stopped(view: &Requests, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let why = view.stopped()?;
    Some(
        div()
            .id("approval-stopped")
            .px(space::BLOCK)
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(why.to_owned())
            .into_any_element(),
    )
}

fn verbs(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Option<AnyElement> {
    let shown = view.shown()?;
    if shown.actions.is_empty() {
        return None;
    }
    let acting = view.acting();
    let buttons = shown.actions.iter().enumerate().map(|(at, action)| {
        let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.act(at, cx));
        let kind = match at {
            0 => design::Kind::Primary,
            _ => design::Kind::Outline,
        };
        design::button(
            format!("approval-verb-{at}"),
            action.label.clone(),
            ladder,
            theme,
            press,
        )
        .kind(kind)
        .busy(acting == Some(at))
    });
    Some(
        div()
            .flex()
            .gap(space::SM)
            .p(space::BLOCK)
            .pt(space::XS)
            .when(ladder.touch, |verbs| verbs.flex_col().items_stretch())
            .children(buttons)
            .into_any_element(),
    )
}

fn quiet(id: &'static str, text: String, ladder: &Ladder, theme: &Theme) -> AnyElement {
    div()
        .id(id)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text)
        .into_any_element()
}
