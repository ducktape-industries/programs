//! A change's conversation: its body, its reviews, and the replies in
//! chat's hidden channel beneath them, with a composer at the end.
use view::prelude::*;

use crate::Forge;
use crate::Stage;
use crate::ci;
use crate::select::{ChangeEvent, CheckGroup};
use crate::state::verdict_verb;
use crate::ui::answers::with_its_answers;
use crate::ui::components::{badge, button, check_mark, empty_state, id, line_comment, quiet};
use crate::ui::{reading, scroller, segments};
use crate::via::Act;
use crate::words;
use conversations_contract::MsgRow;
use forge_contract::{Change, CheckState, CommitStatus, PageResponse, Reply, Review};
use view::design::{Ladder, UNDER_NAME, timeline_head};
use view::faces::Wearer;

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some((change, _, _, reviews)) = forge.change() else {
        return div().into_any_element();
    };
    let mut column = scroller("forge-conversation")
        .px(crate::ui::PAGE_X)
        .py(design::space::BLOCK)
        .gap(design::space::LG)
        .children(
            crate::ui::line::render(forge, ladder, theme, cx)
                .map(|line| line.pb(design::space::SM)),
        );
    let written = description(forge, change, cx, theme, ladder);
    column = column.children(written.map(|written| {
        div()
            .id(id("forge-change-body"))
            .pb(design::space::LG)
            .border_b_1()
            .border_color(theme.border)
            .child(written)
    }));
    if let Some(checks) = checks(forge, theme, ladder, cx) {
        column = column.child(checks);
    }
    column = column.children(unplaced(forge, reviews, cx, theme, ladder));
    column = column.child(messages(forge, cx, theme, ladder));
    // a reply on its way, or one that did not land, over the box
    let reply = forge.reply_scope();
    if let Some(scope) = reply.filter(|scope| !forge.pending_in(scope).is_empty()) {
        column = column.child(crate::ui::pending_lines(forge, &scope, cx, theme, ladder));
    }
    column
        .children(composer(forge, cx, theme, ladder))
        .into_any_element()
}

/// What its author wrote of the change, where they wrote anything.
pub(crate) fn description(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    (!change.body.trim().is_empty()).then(|| {
        markdown::desktop::render_blocks(
            "forge-change-body-text",
            &forge.written(&change.body),
            theme,
            &crate::markdown::links(Vec::new(), forge, cx),
            &mut forge.fences_of_the_change("body", "forge-change-body-text", ladder, theme, cx),
        )
        .into_any_element()
    })
}

/// What became of the change and what was said of it, and nothing where nothing was.
pub(crate) fn talk(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let Some((.., reviews)) = forge.change() else {
        return Vec::new();
    };
    let mut talk = unplaced(forge, reviews, cx, theme, ladder);
    let stands_there =
        |lines: &view::Paged<MsgRow, Forge>| lines.failed().is_some() | !lines.rows().is_empty();
    if forge.talk_lines().is_some_and(stands_there) {
        talk.push(messages(forge, cx, theme, ladder));
    }
    talk
}

/// Until chat answers, the reviews stand on their own; once it has, each
/// sits in the timeline where forge posted its line.
fn unplaced(
    forge: &Forge,
    reviews: &PageResponse<Review>,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let placed = |review: &Review| {
        let mut lines = forge.conversation().into_iter().flatten();
        lines.any(|row| crate::select::review_told_by(row) == Some(review.id))
    };
    let unplaced = reviews.items.iter().filter(|review| !placed(review));
    let unplaced: Vec<&Review> = unplaced.collect();
    (unplaced.into_iter())
        .map(|review| review_card(forge, review, cx, theme, ladder))
        .collect()
}

/// One review as a timeline event: who, what they concluded (the verdict
/// is the verb), the block it landed in, then what it says and the line
/// comments it carried, quoted.
fn review_card(
    forge: &Forge,
    review: &Review,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let author = forge.who_did(&review.author, Act::Reviewed(review.height));
    let outdated = forge.outdated(&review.draft.commit_oid);
    let wearer = forge.faces().by(&review.author);
    let (verb, when) = (
        verdict_verb(review.draft.verdict),
        words::block(review.height),
    );
    let said = design::heard([format!("{author} {verb}"), when.clone()]);
    let mut head = timeline_head(
        design::face(wearer, design::size::AVATAR, theme),
        Some(author),
        verb,
        when,
        theme,
    );
    if outdated {
        head = head.child(badge(
            id(format!("forge-review-outdated-{}", review.id)),
            say!(outdated),
            ladder,
            theme.warning,
            theme.warning_soft,
        ));
    }
    let mut card = div()
        .id(id(format!("forge-review-{}", review.id)))
        .role(Role::Group)
        .aria_label(said)
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(head);
    if !review.draft.body.trim().is_empty() {
        let part = format!("review-{}", review.id);
        let drawn_as = format!("forge-review-body-{}", review.id);
        card = card.child(div().pl(UNDER_NAME).child(markdown::desktop::render_blocks(
            &drawn_as,
            &forge.written(&review.draft.body),
            theme,
            &crate::markdown::links(Vec::new(), forge, cx),
            &mut forge.fences_of_the_change(&part, &drawn_as, ladder, theme, cx),
        )));
    }
    for (at, comment) in review.draft.comments.iter().enumerate() {
        let key = format!("forge-review-{}-comment-{at}", review.id);
        card = card.child(
            div().pl(UNDER_NAME).child(
                div()
                    .pl(design::space::MD)
                    .border_l_1()
                    .border_color(theme.border_strong)
                    .child(line_comment(key, comment, ladder, theme, cx)),
            ),
        );
    }
    card.into_any_element()
}

fn line(
    forge: &Forge,
    row: &conversations_contract::MsgRow,
    event: ChangeEvent,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let (change, ..) = forge.change()?;
    let key = row.message_id.clone();
    let (by, what) = match event {
        ChangeEvent::Reply => return Some(message(forge, row, cx, ladder, theme)),
        ChangeEvent::Review(review) => return Some(review_card(forge, review, cx, theme, ladder)),
        ChangeEvent::Told => (Some(&row.author), row.notice()?.detail.clone()),
        ChangeEvent::Opened => (Some(&change.author), say!(opened_this_change).to_owned()),
        ChangeEvent::Merged { by, oid } => (by, words::merged_into(&change.into, oid)),
        ChangeEvent::Closed { by } => (by, say!(closed_this_change).to_owned()),
    };
    let who = by.map(|by| forge.who_did_event(by, event, row));
    let wearer = by.map_or_else(Wearer::unknown, |by| forge.faces().by(by));
    let line = design::timeline_event(
        id(format!("forge-event-{key}")),
        design::face(wearer, design::size::AVATAR, theme),
        who,
        &what,
        words::block(row.height),
        theme,
    );
    Some(line.into_any_element())
}

fn message(
    forge: &Forge,
    message: &MsgRow,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let author = forge.principal_name(&message.author);
    let wearer = forge.faces().by(&message.author);
    let part = format!("message-{}", message.message_id);
    let drawn_as = format!("forge-message-body-{}", message.message_id);
    let when = words::block(message.height);
    let said = design::heard([say!(author_replied, author), when.clone()]);
    div()
        .id(id(format!("forge-message-{}", message.message_id)))
        .role(Role::Group)
        .aria_label(said)
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(timeline_head(
            design::face(wearer, design::size::AVATAR, theme),
            Some(author),
            say!(replied),
            when,
            theme,
        ))
        .child(div().pl(UNDER_NAME).child(markdown::desktop::render_blocks(
            &drawn_as,
            &forge.labelled(&forge.said(message)),
            theme,
            &crate::markdown::links(Vec::new(), forge, cx),
            &mut forge.fences_of_the_change(&part, &drawn_as, ladder, theme, cx),
        )))
        .into_any_element()
}

/// The hidden chat channel of this change, in chat's row shape.
fn messages(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    if forge.change().is_none() {
        return div().into_any_element();
    }
    let Some(lines) = forge.talk_lines().filter(|lines| !lines.is_loading()) else {
        return reading("forge-conversation", forge.talk_to_come(), theme, ladder);
    };
    if let Some(refusal) = lines.failed() {
        let retry = cx.listener(|forge, _: &ClickEvent, _, cx| forge.retry_conversation(cx));
        let said = design::sentence(refusal);
        return design::refused("forge-conversation", said, ladder, theme, retry)
            .into_any_element();
    }
    if lines.rows().is_empty() {
        return empty_state(
            id("forge-conversation-empty"),
            "message-square",
            say!(no_replies_yet),
            say!(this_changes_channel_is_quiet),
            ladder,
            theme,
        )
        .into_any_element();
    }
    let unknown = |line: &MsgRow| forge.is_forge_line(line).is_none();
    if lines.rows().iter().all(unknown) {
        return reading("forge-conversation", forge.talk_to_come(), theme, ladder);
    }
    let earlier = cx.listener(|forge, _: &ClickEvent, _, cx| forge.show_earlier_lines(cx));
    let named = ("forge-conversation-earlier", say!(messages));
    let earlier = design::show_earlier(lines.further(), named, ladder, theme, earlier);
    let mut column = div()
        .id(id("forge-conversation-messages"))
        .flex()
        .flex_col()
        .gap(design::space::BLOCK)
        .children(earlier.map(|earlier| earlier.px_0()));
    let rows = view::keyed(lines.rows().iter().rev(), |message| {
        format!("forge-message-{}", message.message_id)
    });
    for (_, row) in rows {
        let event = forge.change_event(row);
        let said = event.and_then(|event| line(forge, row, event, cx, theme, ladder));
        let look = (ladder, theme);
        let answered = said.map(|said| with_its_answers(forge, row, said, message, cx, look));
        column = column.children(answered);
    }
    column.into_any_element()
}

/// The box a reply is written in; none for whoever only reads.
fn composer(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let reply = forge.reply().filter(|_| !forge.only_reads())?;
    let send = cx.listener(|forge, _: &ClickEvent, window, cx| forge.post_reply(window, cx));
    let replying = forge.reply_scope().is_some_and(|scope| forge.busy(&scope));
    let boxed = design::reply_box(
        "forge",
        reply,
        say!(reply_in_this_change),
        forge.may_write() && !replying,
        ladder,
        theme,
        send,
    );
    Some(boxed.into_any_element())
}

fn checks(
    forge: &Forge,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Forge>,
) -> Option<AnyElement> {
    let groups = forge.check_groups();
    if groups.is_empty() {
        return None;
    }
    let mut block = div()
        .id(id("forge-checks"))
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .pb(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .id(id("forge-checks-title"))
                .role(Role::Heading)
                .aria_level(2)
                .text_size(design::text::SECONDARY)
                .text_color(theme.foreground)
                .child(say!(checks)),
        );
    for group in &groups {
        block = block.child(check_group(forge, group, theme, ladder, cx));
    }
    let ci = forge
        .ci_shown()
        .map(|ci| ci_line(forge, ci, cx, theme, ladder));
    Some(block.children(ci).into_any_element())
}

fn ci_line(
    forge: &Forge,
    ci: ci::Shown,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.start_what_did_not_run(cx));
    let free = !forge.change_scope().is_some_and(|scope| forge.busy(&scope));
    let verb = ci.press.map(|label| {
        button(id("forge-ci-start"), label, ladder, theme, press)
            .kind(design::Kind::Outline)
            .enabled(free)
    });
    div()
        .id(id("forge-ci"))
        .flex()
        .items_center()
        .gap(design::space::MD)
        .child(quiet(ci.said, theme))
        .children(verb)
        .into_any_element()
}

fn check_group(
    forge: &Forge,
    group: &CheckGroup,
    theme: &Theme,
    ladder: &Ladder,
    cx: &mut Context<Forge>,
) -> AnyElement {
    let key = "head";
    let head = div()
        .id(id(format!("forge-checks-{key}")))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .child(words::checked_on(&group.commit))
                .text_size(design::text::CAPTION)
                .text_color(theme.muted),
        );
    let column = div().flex().flex_col().gap(design::space::XS).child(head);
    let Some(query) = forge.statuses_query(&group.commit) else {
        return column.into_any_element();
    };
    let rows: Vec<AnyElement> = match forge.stage(&query) {
        Stage::Loading => {
            vec![reading(
                "forge-checks",
                words::READING_CHECKS,
                theme,
                ladder,
            )]
        }
        Stage::Failed(refusal) => {
            let checks = "forge-checks";
            vec![crate::ui::refused(
                &query, checks, refusal, cx, theme, ladder,
            )]
        }
        Stage::Ready(Reply::Statuses { page, .. }) if page.items.is_empty() => {
            let unsaid = forge.ci_shown().is_none();
            let none = unsaid.then(|| quiet(say!(nothing_has_reported_on_this), theme));
            none.into_iter().collect()
        }
        Stage::Ready(Reply::Statuses { page, .. }) => {
            let segments = segments::render(forge, &group.commit, &page.items, ladder, theme, cx)
                .py(design::space::SM);
            let checks = (page.items.iter())
                .map(|status| check_row(forge, (key, &group.commit), status, theme, ladder, cx));
            std::iter::once(segments.into_any_element())
                .chain(checks)
                .collect()
        }
        Stage::Ready(_) => Vec::new(),
    };
    column.children(rows).into_any_element()
}

fn check_row(
    forge: &Forge,
    (key, commit): (&str, &str),
    status: &CommitStatus,
    theme: &Theme,
    ladder: &Ladder,
    cx: &App,
) -> AnyElement {
    let (foreground, background) = check_colours(&status.state, theme);
    let reporter = forge.principal_name(&status.reporter);
    let row_id = format!("forge-check-{key}-{reporter}-{}", status.context);
    let log = forge.check_log(status);
    let role = match log {
        Some(_) => Role::Group,
        None => Role::Label,
    };
    div()
        .id(id(row_id.clone()))
        .role(role)
        .aria_label(words::check_said(status, &reporter, log.is_some()))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(check_mark(
            forge,
            commit,
            &row_id,
            &status.state,
            ladder,
            theme,
            cx,
        ))
        .child(
            div()
                .text_size(design::text::SECONDARY)
                .child(words::reported(&reporter, &status.context)),
        )
        .children(words::check_caption(status, log.is_some()).map(|caption| {
            div()
                .child(caption)
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
        }))
        .children(log.map(|log| {
            let key = id(format!("{row_id}-log"));
            design::link(key, say!(open_log), log, ladder, theme)
                .text_color(theme.link)
                .aria_label(words::open_log_of(&status.context))
        }))
        .child(div().flex_1())
        .child(badge(
            id(format!("{row_id}-state")),
            design::capital(status.state.word()),
            ladder,
            foreground,
            background,
        ))
        .into_any_element()
}

fn check_colours(state: &CheckState, theme: &Theme) -> (Hsla, Hsla) {
    match state {
        CheckState::Passed => (theme.success, theme.success_soft),
        CheckState::Pending | CheckState::Superseded { .. } => (theme.muted, theme.surface_raised),
        CheckState::Failed | CheckState::Errored => (theme.danger, theme.danger_soft),
    }
}
