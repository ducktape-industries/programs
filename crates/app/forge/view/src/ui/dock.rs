//! A change's details, one sidebar beside its conversation: who reviewed
//! it and how, what stands between it and its target ref, every line
//! comment in one place, and the channel it talks in.
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::Forge;
use crate::select::{Answered, Standings};
use crate::ui::components::{badge, copied, id, path_text, quiet, short_hex};
use crate::ui::reading;
use crate::via::Act;
use crate::words;
use forge_contract::{ChangeState, Mergeability, Verdict};
use view::design::Ladder;
use view::faces::Wearer;

const SIDEBAR_W: view::Rems = design::widths::SIDE;

pub(crate) fn sidebar(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let column = div()
        .id(id("forge-dock"))
        .w(SIDEBAR_W)
        .flex_none()
        .flex()
        .flex_col()
        .min_h(px(0.))
        .overflow_y_scroll()
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.background);
    if forge.change().is_none() {
        return column.child(reading("forge-dock", words::READING_CHANGE, theme, ladder));
    }
    let who = crate::policies::change_row(forge, ladder, theme)
        .map(|row| row.border_b_1().border_color(theme.border));
    column
        .children(who)
        .child(reviews(forge, theme, ladder))
        .child(merge_status(forge, cx, theme))
        .child(comments(forge, cx, theme))
}

/// A sidebar section: its title (and a quiet note on the right), a
/// hairline under the whole of it.
fn section(key: &str, title: &str, note: Option<String>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id(key.to_owned()))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .items_baseline()
                .mb(design::space::XXS)
                .child(
                    div()
                        .id(id(format!("{key}-title")))
                        .flex_1()
                        .text_type(design::text::SECONDARY)
                        .font_weight(FontWeight::SEMIBOLD)
                        .role(Role::Heading)
                        .aria_level(2)
                        .child(title.to_owned()),
                )
                .children(note.map(|note| {
                    div()
                        .child(note)
                        .text_type(design::text::SECONDARY)
                        .text_color(theme.muted)
                })),
        )
}

/// Each reviewer's latest verdict, then who was asked and has not
/// answered, beside whether a merge needs an approval here.
fn reviews(forge: &Forge, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let mut section = section(
        "forge-reviews",
        say!(reviews),
        forge.reviews_weigh().map(str::to_owned),
        theme,
    );
    let Some(Standings {
        answered: latest,
        asked: waiting,
    }) = forge.standings()
    else {
        return section;
    };
    if latest.is_empty() && waiting.is_empty() {
        return section.child(quiet(say!(nobody_has_reviewed_this_change), theme));
    }
    for (index, answered) in latest.into_iter().enumerate() {
        let Answered {
            who,
            height,
            verdict,
            outdated,
        } = answered;
        let label = words::standing(verdict, outdated);
        let (foreground, background) = match verdict {
            _ if outdated => (theme.warning, theme.warning_soft),
            Verdict::Approve => (theme.success, theme.success_soft),
            Verdict::RequestChanges => (theme.danger, theme.danger_soft),
            Verdict::Comment => (theme.muted, theme.surface_raised),
        };
        section = section.child(person(
            forge.who_did(who, Act::Reviewed(height)),
            forge.faces().by(who),
            badge(
                id(format!("forge-reviewer-verdict-{index}")),
                design::capital(label),
                ladder,
                foreground,
                background,
            ),
            theme,
        ));
    }
    for (index, who) in waiting.into_iter().enumerate() {
        section = section.child(person(
            forge.principal_name(who),
            forge.faces().by(who),
            badge(
                id(format!("forge-reviewer-asked-{index}")),
                say!(asked),
                ladder,
                theme.muted,
                theme.surface_raised,
            ),
            theme,
        ));
    }
    section
}

/// A reviewer's line: face, name, their verdict on the right.
fn person(name: String, wearer: Wearer, verdict: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            design::face(wearer, design::size::AVATAR_SM, theme)
                .border_1()
                .border_color(theme.border)
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(div().flex_1().min_w(px(0.)).truncate().child(name))
        .child(verdict)
}

/// Whether the change can merge, how far apart its endpoints are, and the
/// two heads.
fn merge_status(forge: &Forge, cx: &Context<Forge>, theme: &Theme) -> Stateful<Div> {
    let mut section = section("forge-merge-status", say!(merge_status), None, theme);
    let Some((change, _, target, _)) = forge.change() else {
        return section;
    };
    let target = target.as_deref();
    let ends = |section: Stateful<Div>| {
        let ladder = &design::POINTER;
        let source = forge.own_head().map(String::as_str);
        let source = head(forge, "source", source, cx, ladder, theme);
        let target = head(forge, "target", target, cx, ladder, theme);
        section
            .child(fact(say!(source_head), source, theme))
            .child(fact(say!(target_head), target, theme))
    };
    if change.state != ChangeState::Open {
        let merged = change.merge_oid.as_deref();
        let merged =
            merged.map(|oid| head(forge, "merged", Some(oid), cx, &design::POINTER, theme));
        return ends(section.children(merged.map(|merged| fact(say!(merged_as), merged, theme))));
    }
    let comparison = forge.compare();
    let verdict = words::mergeability(comparison, forge.is_comparing());
    let tone = match comparison.map(|c| c.mergeability) {
        Some(Mergeability::UpToDate) | None => theme.muted,
        Some(Mergeability::FastForward) => theme.success,
        Some(Mergeability::Diverged) => theme.warning,
        Some(Mergeability::Unrelated) => theme.danger,
    };
    let verdict_id = "forge-mergeability-verdict";
    let said = match verdict {
        Some(verdict) => div().id(verdict_id).text_color(tone).child(verdict),
        None => design::reading(verdict_id, words::COMPARING, theme),
    };
    section = section.child(fact(say!(mergeability), said, theme));
    if let Some(comparison) = comparison {
        section = section.child(fact(say!(distance), words::distance(comparison), theme));
    }
    ends(section)
}

fn head_named(end: &str) -> &'static str {
    match end {
        "source" => say!(source_head_in_text),
        "target" => say!(target_head_in_text),
        _ => say!(merged_head),
    }
}

pub(crate) fn head(
    forge: &Forge,
    end: &str,
    oid: Option<&str>,
    cx: &Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let Some(oid) = oid else {
        return div().child(say!(gone));
    };
    let (key, what) = (format!("forge-{end}-head"), head_named(end));
    let value = design::value_to_copy(key, what, oid, ladder, theme);
    copied(value.shown(short_hex(oid)).mono(), forge, cx)
}

fn fact(label: &str, value: impl IntoElement, theme: &Theme) -> Div {
    design::fact(label.to_owned(), value, &design::POINTER, theme)
}

/// Every line comment of this change, mine pending first, each opening
/// its file in the Files tab.
fn comments(forge: &Forge, cx: &mut Context<Forge>, theme: &Theme) -> Stateful<Div> {
    let Some((_, _, _, reviews)) = forge.change() else {
        return section("forge-comments", say!(line_comments), None, theme);
    };
    let mut rows = Vec::new();
    if let Some(review) = forge.review() {
        for staged in &review.comments {
            rows.push(Comment {
                key: format!("forge-comment-draft-{}", staged.anchor()),
                path: staged.path.clone(),
                stands: words::pending_at(&staged.path, staged.line),
                says: staged.body.text(),
            });
        }
    }
    for review in &reviews.items {
        let author = forge.who_did(&review.author, Act::Reviewed(review.height));
        for comment in &review.draft.comments {
            let path = path_text(&comment.path);
            rows.push(Comment {
                key: format!("forge-comment-{}-{path}-{}", review.id, comment.line),
                path: comment.path.clone(),
                stands: format!("{path}:{} · {author}", comment.line),
                says: comment.body.clone(),
            });
        }
    }
    let count = rows.len();
    let section = section(
        "forge-comments",
        say!(line_comments),
        (count > 0).then(|| count.to_string()),
        theme,
    );
    match count {
        0 => section.child(quiet(say!(nobody_has_written_on_line), theme)),
        _ => section.child(comment_list(
            forge,
            (rows, reviews.next.is_some()),
            cx,
            theme,
        )),
    }
}

/// A line comment as the sidebar names it: the file it opens, where it stands and what it says.
struct Comment {
    key: String,
    path: Vec<u8>,
    stands: String,
    says: String,
}

fn comment_list(
    forge: &Forge,
    (rows, goes_on): (Vec<Comment>, bool),
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> Stateful<Div> {
    let presses = rows.iter().map(|comment| {
        let path = comment.path.clone();
        let jump = cx.listener(move |forge, _: &ClickEvent, _, cx| {
            forge.open_file_comment(path.clone(), cx)
        });
        design::Presses::of(comment.key.clone()).press(jump)
    });
    let presses = presses.collect();
    let moved = cx.processor(|forge, stand: design::Stand, _, cx| {
        forge.on_page.comments = stand;
        cx.notify();
    });
    let stand = &forge.on_page.comments;
    let list = "forge-comments-list";
    let list = design::options(list, say!(line_comments), stand, presses, moved);
    let (list, made) = design::partly(list, goes_on);
    let theme = *theme;
    let rows = rows.into_iter().enumerate().map(|(at, comment)| {
        let named = design::heard([comment.stands.clone()]);
        let row = div()
            .child(comment.stands)
            .id(id(comment.key))
            .truncate()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .hover(move |style| style.text_color(theme.foreground));
        made.option(at, row, false)
            .aria_label(named)
            .aria_description(comment.says)
    });
    list.flex().flex_col().children(rows)
}
