//! A change (Expo `app/(tabs)/forge/[repo]/changes/[n]/index.tsx`, boards
//! 68, 69; its tab bodies in `src/forge/change.tsx`): `<title> · #n` over
//! its repository and endpoints, Actions behind ⋮ (Edit, Close, Copy link);
//! its state and who wants what; its turn in the merge line; Conversation · Commits · Files ·
//! Details. The conversation ends in the Merge / review bar and the
//! reply box.
//!
//! Reads `Query::Change`, its comparison, its log (Commits), its diff
//! (Files) and its channel's rows; writes Merge, Close (asked twice), a
//! reply (`post_reply`), the files ticked as read, and starts a review.
use view::design::{Kind, Ladder, Nav};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful, UntilRead};

use super::parts::{self, Row, Tint, Tone};
use super::tabs;
use crate::Forge;
use crate::Stage;
use crate::ci;
use crate::id;
use crate::markdown;
use crate::select::{Answered, ChangeEvent, Standings};
use crate::state::{ChangeTab, Scope, Sheet, change_key, verdict_label};
use crate::ui::answers::with_its_answers;
use crate::ui::components::{Count, check_mark, line_comment, uncompared};
use crate::ui::dock::head;
use crate::ui::{counts, segments};
use crate::via::Act;
use crate::words::{self, path_text};
use ::markdown::phone as document;
use forge_contract::{
    Change, ChangeState, CheckState, Content, FileDiff, PageResponse, Principal, Reply, Review,
    Verdict,
};
use view::design::short_hex;

pub(super) fn render(
    forge: &Forge,
    nav: Nav,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let repo = forge.repo_name();
    let n = forge.nav().change.unwrap_or_default();
    let (title, caption) = match forge.change() {
        Some((change, ..)) => (
            format!("{} · #{n}", change.title),
            format!("{repo} · {}", parts::endpoints(&change.from, &change.into)),
        ),
        None => (format!("#{n}"), repo.clone()),
    };
    let actions =
        cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_sheet(Sheet::ChangeActions, cx));
    let page = design::page("forge-page-change", title, nav, ladder, theme)
        .caption(caption)
        .trailing(design::icon_button(
            id(ACTIONS_BUTTON),
            design::done_icon(
                "ellipsis-vertical",
                say!(link_copied),
                forge.on_page.answers.of(ACTIONS_BUTTON, cx),
                ladder.icon,
                theme,
            ),
            say!(actions),
            ladder,
            theme,
            actions,
        ))
        .children(parts::notices(forge, cx, ladder, theme));
    let Some((change, _, _, _)) = forge.change() else {
        let Some(query) = forge.change_query() else {
            return page.into_any_element();
        };
        let reading = parts::stage(
            forge,
            &query,
            "forge-change",
            words::READING_CHANGE,
            cx,
            (ladder, theme),
        );
        return page.children(reading.err()).into_any_element();
    };
    let line = state_line(forge, change, ladder, theme);
    let branch = (!ladder.narrow).then(|| {
        crate::ui::branch::branch_beside_its_target(forge, change, cx, ladder, theme)
            .into_any_element()
    });
    let mut under = vec![line.into_any_element()];
    under.extend(branch);
    under.push(strip(forge, cx, ladder, theme).into_any_element());
    let scope = Scope::Change(change_key(&repo, n));
    under.extend(parts::pending(forge, &scope, cx, ladder, theme));
    under.push(tab(forge, cx, ladder, theme).into_any_element());
    page.children(parts::under_the_title(
        ("forge-change-whole", say!(the_change)),
        under,
        ladder,
    ))
    .into_any_element()
}

/// The state badge and `<author> wants <source> → <target> · head
/// <short>` (`wanted` once it is merged or closed) in the data face
/// (`change.tsx` `wants`); 16 in, 12 over, 6 under.
fn state_line(forge: &Forge, change: &Change, ladder: &Ladder, theme: &Theme) -> Div {
    let author = forge.principal_name(&change.author);
    let wants = format!(
        "{} {}",
        words::wants(&author, change.state),
        parts::endpoints(&change.from, &change.into)
    );
    let wants = match forge.own_head() {
        Some(head) => say!(wants_head_head, wants, head = short_hex(head)),
        None => wants,
    };
    let wants = design::beside(parts::caption(wants, ladder, theme))
        .id(id("forge-change-wants"))
        .font_family(design::fonts::FAMILY_MONO);
    design::wraps(div().flex().gap(design::space::SM), ladder)
        .flex_none()
        .items_center()
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .pb(design::space::XS)
        .child(parts::state_badge(
            change.state,
            "forge-change-state",
            ladder,
            theme,
        ))
        .child(forge.accounts.once_named(wants, [author.as_str()]))
}

// ------------------------------------------------------------------ tabs

/// A tab of the change page: one of the model's, or Details (which the
/// desktop docks beside them).
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Of(ChangeTab),
    Details,
}

const ACTIONS_BUTTON: &str = "forge-change-actions";

const TABS: [Tab; 4] = [
    Tab::Of(ChangeTab::Conversation),
    Tab::Of(ChangeTab::Commits),
    Tab::Of(ChangeTab::Files),
    Tab::Details,
];

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Of(tab) => tab.label(),
            Tab::Details => say!(details),
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Tab::Of(tab) => tab.slug(),
            Tab::Details => "details",
        }
    }

    fn open(self, forge: &mut Forge, cx: &mut Context<Forge>) {
        match self {
            Tab::Of(tab) => forge.open_change_tab(tab, cx),
            Tab::Details => forge.open_details(cx),
        }
    }

    /// What the tab holds ([`Forge::change_tab_count`]); Details counts
    /// nothing.
    fn count(self, forge: &Forge) -> Option<Count> {
        match self {
            Tab::Of(tab) => Some(Count::from(forge.change_tab_count(tab))),
            Tab::Details => None,
        }
    }
}

fn shown(forge: &Forge) -> Tab {
    match forge.on_page.details {
        true => Tab::Details,
        false => Tab::Of(forge.nav().change_tab),
    }
}

/// The four tabs (`Strip`), one Tab stop whose arrows open the next tab
/// as they reach it.
fn strip(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let open = shown(forge);
    let at = TABS.iter().position(|tab| *tab == open).unwrap_or(0);
    let pick = move |forge: &mut Forge, index: usize, _: &mut Window, cx: &mut Context<Forge>| {
        if let Some(tab) = TABS.get(index) {
            tab.open(forge, cx);
        }
    };
    let bar = design::composite(id("forge-change-tabs"), Role::TabList, say!(change))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at, TABS.len())
        .on_move(cx.processor(pick))
        .on_press(
            cx.listener(move |forge, press: &design::Press, window, cx| {
                pick(forge, press.index, window, cx)
            }),
        );
    let items = bar.items();
    let mut bar = design::strip(bar.build(), ladder, theme);
    for (index, tab) in TABS.into_iter().enumerate() {
        bar = bar.child(items.placed(
            index,
            parts::strip_tab(
                id(format!("forge-change-tab-{}", tab.slug())),
                tab.label(),
                tab.count(forge),
                tab == open,
                ladder,
                theme,
                items.click(index),
            ),
            Role::Tab,
        ));
    }
    bar
}

/// The open tab's body, filling the rest of the page.
fn tab(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> UntilRead {
    let (ladder, theme) = (*ladder, *theme);
    let room = parts::under(div().id(id("forge-change-tab-shown")), &ladder);
    let is_read = forge.is_page_read();
    cx.until_read(room, shown(forge).slug(), is_read, move |forge, _, cx| {
        parts::under(div(), &ladder).child(body(forge, cx, &ladder, &theme))
    })
}

fn body(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let Some((change, _, _, _)) = forge.change() else {
        return div().into_any_element();
    };
    match shown(forge) {
        Tab::Of(ChangeTab::Conversation) => conversation(forge, change, cx, ladder, theme),
        Tab::Of(ChangeTab::Commits) => commits(forge, cx, ladder, theme),
        Tab::Of(ChangeTab::Files) => {
            let is_reviewed = change.state == ChangeState::Open && forge.review().is_some();
            let bar = is_reviewed.then(|| review_bar(forge, cx, ladder, theme));
            parts::under(div().id(id("forge-files-pane")), ladder)
                .child(files(forge, cx, ladder, theme))
                .children(bar.map(|bar| bar.pb(design::space::LG)))
                .into_any_element()
        }
        Tab::Details => details(forge, cx, ladder, theme),
    }
}

// ------------------------------------------------------------------ Conversation

/// The body, the change's own events, its reviews (advisory), the
/// replies in its channel; under them, while it is open, why Merge is off
/// and the Merge / review bar; then the reply box.
fn conversation(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let (open, writes) = (change.state == ChangeState::Open, !forge.only_reads());
    parts::under(div().id(id("forge-conversation-pane")), ladder)
        .child(timeline(forge, change, cx, ladder, theme))
        .children(open.then(|| merge_gate(forge, ladder, theme)).flatten())
        .children((open & writes).then(|| review_bar(forge, cx, ladder, theme)))
        .children((forge.talk().filter(|_| writes)).map(|_| composer(forge, cx, ladder, theme)))
        .into_any_element()
}

fn timeline(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let body = description(forge, change, cx, ladder, theme)
        .map(|body| div().p(design::space::BLOCK).child(body));
    let reviewed = reviewed(forge, cx, ladder, theme);
    let reviewed = match reviewed.is_empty() {
        true => vec![
            parts::quiet(
                id("forge-reviews-none"),
                say!(nobody_has_reviewed_this_change),
                ladder,
                theme,
            )
            .into_any_element(),
        ],
        false => reviewed,
    };
    parts::rest(div().id(id("forge-conversation")), ladder)
        .overflow_y_scroll()
        .track_scroll(&forge.talk_scroll)
        .flex()
        .flex_col()
        .pb(design::space::BLOCK)
        .children(crate::ui::line::render(forge, ladder, theme, cx))
        .children(body)
        .children(checks(forge, ladder, theme, cx))
        .children(events(forge, change, cx, ladder, theme))
        .child(section_aside(
            "forge-reviews-head",
            say!(reviews),
            forge.reviews_weigh(),
            ladder,
            theme,
        ))
        .children(reviewed)
        .child(design::section_head(
            id("forge-replies-head"),
            say!(replies),
            ladder,
            theme,
        ))
        .children(replies(forge, cx, ladder, theme))
}

/// What its author wrote of the change, where they wrote anything.
pub(crate) fn description(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    (!change.body.trim().is_empty()).then(|| {
        let blocks = forge.written(&change.body);
        let links = markdown::links(Vec::new(), forge, cx);
        document::markdown(
            "forge-change-body",
            &blocks,
            &links,
            &mut forge.fences_of_the_change("body", "forge-change-body", ladder, theme, cx),
            ladder,
            theme,
        )
    })
}

/// What became of the change and what was said of it, and nothing where nothing was.
pub(crate) fn talk(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let mut talk = events(forge, change, cx, ladder, theme);
    talk.extend(reviewed(forge, cx, ladder, theme));
    let is_a_reply = |row| forge.is_forge_line(row) == Some(false);
    let is_replied_to = (forge.conversation()).is_some_and(|mut rows| rows.any(is_a_reply));
    let is_cut_off = |lines: &Paged<conversations_contract::MsgRow, Forge>| {
        lines.failed().is_some() | lines.goes_on()
    };
    if is_replied_to | forge.talk_lines().is_some_and(is_cut_off) {
        talk.extend(replies(forge, cx, ladder, theme));
    }
    talk
}

fn reviewed(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let reviews = forge
        .change()
        .map(|(.., reviews)| reviews.items.as_slice())
        .unwrap_or_default();
    (reviews.iter())
        .map(|review| {
            let said = review_line(forge, review, cx, ladder, theme);
            match forge.line_of(review) {
                Some(row) => with_its_answers(forge, row, said, answer_line, cx, (ladder, theme)),
                None => said,
            }
        })
        .collect()
}

/// A section head with a word at its right (`SectionHead` `right`).
fn section_aside(
    key: &str,
    label: &str,
    aside: Option<&'static str>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::section_head(id(key.to_owned()), label.to_owned(), ladder, theme).children(aside)
}

/// The change's own events from forge's lines that are no review's
/// (`eventsOf`, as [`Forge::change_event`] reads them): the first opened
/// it, a later one is how it ended.
fn events(
    forge: &Forge,
    change: &Change,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let rows = forge.conversation().into_iter().flatten();
    rows.filter_map(|row| {
        let event = forge.change_event(row)?;
        let (by, what) = match event {
            ChangeEvent::Opened => (Some(&change.author), say!(opened_this_change).to_owned()),
            ChangeEvent::Merged { by, oid } => (by, words::merged_into(&change.into, oid)),
            ChangeEvent::Closed { by } => (by, say!(closed_this_change).to_owned()),
            ChangeEvent::Told => (Some(&row.author), row.notice()?.detail.clone()),
            ChangeEvent::Reply | ChangeEvent::Review(_) => return None,
        };
        let who = by.map(|by| forge.who_did_event(by, event, row));
        let who = who.unwrap_or_default();
        let wearer = by.map_or_else(Wearer::unknown, |by| forge.faces().by(by));
        let said = div().text_color(theme.muted).child(what).into_any_element();
        let line = TimelineLine {
            key: format!("forge-event-{}", row.message_id),
            name: who,
            wearer,
            agent: false,
            meta: words::block(row.height),
            inset: forge.inset(),
        };
        let line = line.draw(vec![said], ladder, theme);
        let look = (ladder, theme);
        Some(with_its_answers(forge, row, line, answer_line, cx, look))
    })
    .collect()
}

/// A timeline line (`Line`): the face, the name medium (and Agent),
/// a quiet meta beside it, what it says under the name; 16 in, 8 over and
/// under, 12 between the face and the words. A link's card sets it in itself ([`Forge::inset`]).
struct TimelineLine {
    key: String,
    name: String,
    wearer: Wearer,
    agent: bool,
    meta: String,
    inset: view::Rems,
}

impl TimelineLine {
    fn draw(self, said: Vec<AnyElement>, ladder: &Ladder, theme: &Theme) -> AnyElement {
        let face = design::face(self.wearer, ladder.avatar, theme);
        let named = design::heard([self.name.clone(), self.meta.clone()]);
        let head = design::wraps(div().flex().gap(design::space::SM), ladder)
            .items_center()
            .child(
                design::one_line(div().min_w(px(0.)), ladder)
                    .font_weight(FontWeight::MEDIUM)
                    .child(self.name),
            )
            .when(self.agent, |head| {
                head.child(parts::badge(
                    id(format!("{}-agent", self.key)),
                    say!(agent),
                    Tint::Highlight,
                    ladder,
                    theme,
                ))
            })
            .child(
                div()
                    .flex_none()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(self.meta),
            );
        div()
            .id(id(self.key))
            .role(Role::Group)
            .aria_label(named)
            .flex()
            .gap(design::space::LG)
            .map(|line| design::wraps(line, ladder))
            .px(self.inset)
            .py(design::space::SM)
            .child(face)
            .child(
                design::beside(div())
                    .flex()
                    .flex_col()
                    .gap(design::space::HAIR)
                    .child(head)
                    .children(said),
            )
            .into_any_element()
    }
}

/// One review (`ReviewLine`): its verdict as a badge under the name (and
/// `outdated`), what it says, each line comment as `path:line — body` in
/// the data face.
fn review_line(
    forge: &Forge,
    review: &Review,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let label = verdict_label(review.draft.verdict);
    let tint = match review.draft.verdict {
        Verdict::Approve => Tint::Ok,
        Verdict::RequestChanges => Tint::Warn,
        Verdict::Comment => Tint::Plain,
    };
    let outdated = forge.outdated(&review.draft.commit_oid).then(|| {
        parts::badge(
            id(format!("forge-review-outdated-{}", review.id)),
            say!(outdated),
            Tint::Warn,
            ladder,
            theme,
        )
    });
    let badges = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .child(parts::badge(
            id(format!("forge-review-verdict-{}", review.id)),
            label,
            tint,
            ladder,
            theme,
        ))
        .children(outdated);
    let body = (!review.draft.body.trim().is_empty()).then(|| {
        let part = format!("review-{}", review.id);
        let drawn_as = format!("forge-review-body-{}", review.id);
        document::markdown(
            &drawn_as,
            &forge.written(&review.draft.body),
            &markdown::links(Vec::new(), forge, cx),
            &mut forge.fences_of_the_change(&part, &drawn_as, ladder, theme, cx),
            ladder,
            theme,
        )
    });
    let comments = review.draft.comments.iter().enumerate();
    let comments = comments.map(|(at, comment)| {
        let key = format!("forge-review-{}-comment-{at}", review.id);
        line_comment(key, comment, ladder, theme, cx)
            .font_family(design::fonts::FAMILY_MONO)
            .into_any_element()
    });
    let said = std::iter::once(badges.into_any_element())
        .chain(body)
        .chain(comments)
        .collect();
    let line = TimelineLine {
        key: format!("forge-review-{}", review.id),
        name: forge.who_did(&review.author, Act::Reviewed(review.height)),
        wearer: forge.faces().by(&review.author),
        agent: forge.is_agent(&review.author),
        meta: words::block(review.height),
        inset: forge.inset(),
    };
    line.draw(said, ladder, theme)
}

fn replies(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    if let Some(refusal) = forge.talk_lines().and_then(Paged::failed) {
        let retry = cx.listener(|forge, _: &ClickEvent, _, cx| forge.retry_conversation(cx));
        return vec![
            design::refused(
                "forge-conversation",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element(),
        ];
    }
    let rows = forge.conversation().map(|rows| {
        let rows = rows.filter_map(|row| Some((row, forge.is_forge_line(row)?)));
        rows.collect::<Vec<_>>()
    });
    let known = |rows: &Vec<_>| {
        let lines = forge.talk_lines().map_or(&[][..], Paged::rows);
        !rows.is_empty() || lines.is_empty()
    };
    let Some(rows) = rows.filter(known) else {
        return vec![
            (forge.talk_to_come())
                .drawn(id("forge-conversation-loading"), ladder, theme)
                .into_any_element(),
        ];
    };
    let earlier = forge.talk_lines().and_then(|lines| {
        let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.show_earlier_lines(cx));
        let named = ("forge-conversation-earlier", say!(messages));
        design::show_earlier(lines.further(), named, ladder, theme, press)
    });
    let replies = rows.into_iter().filter(|(_, is_forges)| !is_forges);
    let said: Vec<AnyElement> = replies
        .map(|(row, _)| {
            let said = reply_line(forge, row, forge.inset(), cx, (ladder, theme));
            with_its_answers(forge, row, said, answer_line, cx, (ladder, theme))
        })
        .collect();
    let earlier = earlier.into_iter().map(IntoElement::into_any_element);
    let said: Vec<AnyElement> = earlier.chain(said).collect();
    match said.is_empty() {
        true => vec![
            parts::quiet(
                id("forge-conversation-empty"),
                say!(no_replies_yet_this_changes),
                ladder,
                theme,
            )
            .into_any_element(),
        ],
        false => said,
    }
}

fn answer_line(
    forge: &Forge,
    row: &conversations_contract::MsgRow,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    reply_line(forge, row, view::Rems(0.), cx, (ladder, theme))
}

fn reply_line(
    forge: &Forge,
    row: &conversations_contract::MsgRow,
    inset: view::Rems,
    cx: &mut Context<Forge>,
    (ladder, theme): (&Ladder, &Theme),
) -> AnyElement {
    let meta = match row.time {
        0 => words::block(row.height),
        time => design::clock(time),
    };
    let said = forge.labelled(&forge.said(row));
    let line = TimelineLine {
        key: format!("forge-message-{}", row.message_id),
        name: forge.principal_name(&row.author),
        wearer: forge.faces().by(&row.author),
        agent: forge.is_agent(&row.author),
        meta,
        inset,
    };
    let part = format!("message-{}", row.message_id);
    let drawn_as = format!("forge-message-body-{}", row.message_id);
    let body = document::markdown(
        &drawn_as,
        &said,
        &markdown::links(Vec::new(), forge, cx),
        &mut forge.fences_of_the_change(&part, &drawn_as, ladder, theme, cx),
        ladder,
        theme,
    );
    line.draw(vec![body], ladder, theme)
}

/// What forge says stands by Merge, on the warning strip over the bar (`Notice kind="warning"`).
fn merge_gate(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let strip =
        |said: String| parts::notice(id("forge-merge-block"), said, Tone::Warning, ladder, theme);
    if forge.merge_standing().is_none() {
        let said = words::COMPARING_ENDPOINTS.said;
        let asking = strip(said.to_string()).child(design::spinner("comparing", said, theme));
        return Some(asking.into_any_element());
    }
    let by_others = || {
        let said = div()
            .id(id("forge-merge-block"))
            .flex_none()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(forge.merges_by_others()?)
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_t_1()
            .border_color(theme.border);
        Some(said)
    };
    let said = forge.merge_said().map(strip).or_else(by_others);
    said.map(IntoElement::into_any_element)
}

/// Merge (primary) and Start review, or Finish review once one is under
/// way, each half the row; 16 in, 12 over, a hairline above.
fn review_bar(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Div {
    let merge = cx.listener(|forge, _: &ClickEvent, _, cx| forge.merge(cx));
    let mergeable = forge.merge_op().is_some();
    let me = forge.me_principal().is_some();
    let review = match forge.review() {
        Some(_) => {
            let finish = cx.listener(|forge, _: &ClickEvent, _, cx| forge.finishing(true, cx));
            design::button(
                id("forge-finish-review"),
                say!(finish_review),
                ladder,
                theme,
                finish,
            )
            .kind(Kind::Outline)
            .enabled(me && !parts::sending(forge))
            .into_any_element()
        }
        None => {
            let start = cx.listener(|forge, _: &ClickEvent, _, cx| {
                forge.start_review(cx);
                forge.open_change_tab(ChangeTab::Files, cx);
            });
            design::button(
                id("forge-start-review"),
                say!(start_review),
                ladder,
                theme,
                start,
            )
            .kind(Kind::Outline)
            .enabled(me && forge.reviewable())
            .into_any_element()
        }
    };
    design::wraps(div().flex().gap(design::space::LG), ladder)
        .flex_none()
        .px(design::space::BLOCK)
        .pt(design::space::LG)
        .border_t_1()
        .border_color(theme.border)
        .child(parts::share(
            1.,
            design::button(id("forge-merge"), say!(merge), ladder, theme, merge)
                .kind(Kind::Primary)
                .enabled(mergeable),
            ladder,
        ))
        .child(parts::share(1., review, ladder))
}

fn composer(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Div {
    let send = cx.listener(|forge, _: &ClickEvent, window, cx| forge.post_reply(window, cx));
    let me = forge.me_principal().is_some();
    let (Some(reply), Some(scope)) = (forge.reply(), forge.reply_scope()) else {
        return div();
    };
    let goes = me && !reply.is_blank() && !forge.busy(&scope);
    let field = Textarea::new(id("forge-reply"), reply, say!(reply_in_this_change))
        .read_only(!me)
        .placeholder(say!(reply_in_this_change));
    let row = design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_end()
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .child(design::beside(div()).child(design::field(field, ladder, theme)))
        .child(
            design::icon_button(
                id("forge-reply-send"),
                design::icon(design::SENDS, ladder.icon),
                say!(send),
                ladder,
                theme,
                send,
            )
            .filled(design::Woken::sends(goes))
            .enabled(goes),
        );
    div()
        .flex()
        .flex_col()
        .flex_none()
        .children(parts::pending_lines(forge, &scope, cx, ladder, theme))
        .child(row)
}

// ------------------------------------------------------------------ Commits

/// The commits the change brings (`Log` from its source, less what its
/// target reaches).
fn commits(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    match forge.shown_log() {
        Some(query) => {
            let ids = ("forge-change-log", "forge-change-log-list");
            tabs::log(forge, &query, ids, cx, ladder, theme)
        }
        None => uncompared(forge, cx, (ladder, theme)).unwrap_or_else(|| div().into_any_element()),
    }
}

// ------------------------------------------------------------------ Files

/// The file strip (`Files`): `N files · +a −d` and All files, a row per
/// file with its state, its delta and a tick for "read", and what the
/// tick is for.
fn files(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let column = parts::rest(div().id(id("forge-files")), ladder)
        .overflow_y_scroll()
        .flex()
        .flex_col();
    let Some(query) = forge.diff_query() else {
        let comparing = || {
            let key = id("forge-files-comparing");
            words::COMPARING_ENDPOINTS
                .drawn(key, ladder, theme)
                .into_any_element()
        };
        let stands = uncompared(forge, cx, (ladder, theme)).unwrap_or_else(comparing);
        return column.child(stands).into_any_element();
    };
    let (page, total) = match parts::stage(
        forge,
        &query,
        "forge-diff",
        words::READING_DIFF,
        cx,
        (ladder, theme),
    ) {
        Ok(Reply::Diff {
            page, total_files, ..
        }) => (page, *total_files),
        Ok(_) => return column.into_any_element(),
        Err(state) => return column.child(state).into_any_element(),
    };
    let files = &page.items;
    if files.is_empty() {
        return column
            .child(design::empty_state(
                id("forge-files-empty"),
                "send",
                say!(no_changes),
                say!(these_endpoints_hold_same_tree),
                ladder,
                theme,
            ))
            .into_any_element();
    }
    column
        .child(files_head(page, total, cx, ladder, theme))
        .child(file_list(
            (files, page.next.is_some()),
            forge,
            cx,
            ladder,
            theme,
        ))
        .child(parts::quiet(
            id("forge-files-footer"),
            say!(tick_file_once_you_have),
            ladder,
            theme,
        ))
        .into_any_element()
}

/// `N files · +a −d` in the data face, and All files (every file on one
/// page). What the files add and remove is said once every one is read.
fn files_head(
    page: &PageResponse<FileDiff>,
    total: u64,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let changed = crate::select::totals(&page.items);
    let all = cx.listener(|forge, _: &ClickEvent, _, cx| forge.open_all_files(cx));
    let said = div()
        .id(id("forge-files-title"))
        .flex_none()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(say!(files_count, total_files = total));
    design::wraps(div().flex().gap(design::space::SM), ladder)
        .items_center()
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .child(said)
        .when(page.next.is_none(), |head| {
            head.child(counts::delta(
                "forge-files",
                changed,
                ladder.secondary,
                Some(0),
                theme,
            ))
            .child(counts::share("forge-files-share", changed, theme))
        })
        .child(design::button(id("forge-all-files"), say!(all_files), ladder, theme, all).small())
}

fn file_list(
    (files, goes_on): (&[FileDiff], bool),
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let paths: Vec<Vec<u8>> = files
        .iter()
        .map(|file| crate::select::path_of(file).unwrap_or_default())
        .collect();
    let rows = files
        .iter()
        .zip(&paths)
        .zip(0..)
        .map(|(shown, index)| file_row(shown, index, forge, cx, ladder, theme))
        .collect();
    parts::rows_list(
        ("forge-files-list", say!(files)),
        (rows, goes_on),
        move |forge, index, _, cx| forge.single_file(paths.get(index).cloned(), cx),
        forge,
        cx,
        (ladder, theme),
    )
}

/// A file (`Files` row): its path in the data face (muted once read),
/// `<state> · +a −d` (or `· binary`), and the tick.
fn file_row(
    (file, path): (&FileDiff, &Vec<u8>),
    index: usize,
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Row {
    let read = forge
        .file_key(path)
        .is_some_and(|key| forge.viewed.contains(&key));
    let shown = path_text(path);
    let binary = file.hunks.is_empty() && file.content != Content::Text;
    let counted = file.additions > 0 || file.deletions > 0;
    let state = words::file_status(file.status);
    let facts = match (binary, counted) {
        (true, _) => parts::caption(say!(state_binary, state), ladder, theme),
        (false, true) => {
            let delta = counts::delta(
                &format!("forge-file-{shown}"),
                (file.additions, file.deletions),
                ladder.caption,
                counts::turn(index, false),
                theme,
            );
            design::wraps(div().flex().gap(design::space::XS), ladder)
                .items_center()
                .child(parts::caption(format!("{state} ·"), ladder, theme))
                .child(delta)
        }
        (false, false) => parts::caption(state, ladder, theme),
    };
    let toggled = path.to_vec();
    let tick = cx.listener(move |forge, _: &ClickEvent, _, cx| forge.toggle_viewed(&toggled, cx));
    let title = design::one_line(div(), ladder)
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .text_color(if read { theme.muted } else { theme.foreground })
        .child(shown.clone());
    let is_read = read.then(|| say!(viewed).to_owned());
    let said = design::heard([words::file_said(file), is_read.unwrap_or_default()]);
    Row::new(id(format!("forge-file-{shown}")), title)
        .says(said)
        .caption(facts)
        .tail(
            design::tick_box(
                id(format!("forge-viewed-{shown}")),
                say!(viewed_shown, shown),
                read,
                true,
                ladder,
                theme,
                tick,
            )
            .justify_end()
            .consumes_click(),
        )
}

// ------------------------------------------------------------------ Details

/// The desktop's dock as a tab (`Details`): the reviews (each reviewer's
/// latest verdict, then who is asked), the merge status, the line
/// comments.
fn details(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    parts::rest(div().id(id("forge-details")), ladder)
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(crate::policies::change_row(forge, ladder, theme))
        .child(section_aside(
            "forge-details-reviews",
            say!(reviews),
            forge.reviews_weigh(),
            ladder,
            theme,
        ))
        .children(reviewers(forge, ladder, theme))
        .child(design::section_head(
            id("forge-details-merge"),
            say!(merge_status),
            ladder,
            theme,
        ))
        .children(merge_status(forge, cx, ladder, theme))
        .children(line_comments(forge, cx, ladder, theme))
        .into_any_element()
}

/// Each reviewer's latest verdict, then each asked who has not answered
/// ([`Forge::standings`]).
fn reviewers(forge: &Forge, ladder: &Ladder, theme: &Theme) -> Vec<AnyElement> {
    let Some(Standings { answered, asked }) = forge.standings() else {
        return Vec::new();
    };
    let answered: Vec<AnyElement> = answered
        .into_iter()
        .map(|answered| {
            let Answered {
                who,
                height,
                verdict,
                outdated,
            } = answered;
            let tint = match verdict {
                _ if outdated => Tint::Warn,
                Verdict::Approve => Tint::Ok,
                Verdict::RequestChanges => Tint::Danger,
                Verdict::Comment => Tint::Plain,
            };
            person_row(
                forge,
                who,
                forge.who_did(who, Act::Reviewed(height)),
                words::standing(verdict, outdated),
                tint,
                ladder,
                theme,
            )
        })
        .collect();
    let waiting = asked.into_iter().map(|who| {
        let name = forge.principal_name(who);
        person_row(forge, who, name, say!(asked), Tint::Plain, ladder, theme)
    });
    let rows: Vec<AnyElement> = answered.into_iter().chain(waiting).collect();
    match rows.is_empty() {
        true => vec![
            parts::quiet(
                id("forge-details-reviews-none"),
                say!(nobody_has_reviewed_this_change),
                ladder,
                theme,
            )
            .into_any_element(),
        ],
        false => rows,
    }
}

/// A reviewer: the face at 24, the name, what they said as a badge.
fn person_row(
    forge: &Forge,
    who: &Principal,
    name: String,
    word: &str,
    tint: Tint,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let key = format!(
        "forge-details-reviewer-{}",
        who.account().unwrap_or_default()
    );
    let wearer = forge.faces().by(who);
    Row::titled(id(key.clone()), name)
        .lead(design::face(wearer, ladder.avatar_inline, theme))
        .tail(parts::badge(
            id(format!("{key}-badge")),
            design::capital(word),
            tint,
            ladder,
            theme,
        ))
        .draw(ladder, theme)
        .into_any_element()
}

/// Mergeability, the distance, both heads (`gone` once deleted).
fn merge_status(
    forge: &Forge,
    cx: &Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some((change, _, target, _)) = forge.change() else {
        return Vec::new();
    };
    let source = forge.own_head().map(String::as_str);
    let source = head(forge, "source", source, cx, ladder, theme);
    let target = head(forge, "target", target.as_deref(), cx, ladder, theme);
    let ends = [
        parts::key_value(say!(source_head), source, ladder, theme),
        parts::key_value(say!(target_head), target, ladder, theme),
    ];
    if change.state != ChangeState::Open {
        let merged = change.merge_oid.as_deref();
        let merged = merged.map(|oid| head(forge, "merged", Some(oid), cx, ladder, theme));
        return (merged.into_iter())
            .map(|merged| parts::key_value(say!(merged_as), merged, ladder, theme))
            .chain(ends)
            .map(IntoElement::into_any_element)
            .collect();
    }
    let comparison = forge.compare();
    let word = words::mergeability(comparison, forge.is_comparing());
    let distance = comparison.map(|comparison| {
        parts::key_value(
            say!(distance),
            parts::data(words::distance(comparison)),
            ladder,
            theme,
        )
    });
    let said = match word {
        Some(word) => div().id("mergeability").child(word),
        None => design::reading("mergeability", words::COMPARING, theme),
    };
    std::iter::once(parts::key_value(say!(mergeability), said, ladder, theme))
        .chain(distance)
        .chain(ends)
        .map(IntoElement::into_any_element)
        .collect()
}

/// "Line comments" and every one, mine pending first, each opening its
/// file.
fn line_comments(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let pending = forge.review().into_iter().flat_map(|review| {
        review.comments.iter().map(|comment| {
            (
                comment.path.clone(),
                words::pending_at(&comment.path, comment.line),
            )
        })
    });
    let published = forge.published_comments().into_iter().map(|comment| {
        let (path, _, line) = comment.anchor;
        let first = comment.body.lines().next().unwrap_or_default();
        let said = format!("{}:{line} · {} · {first}", path_text(&path), comment.author);
        (path, said)
    });
    let all: Vec<(Vec<u8>, String)> = pending.chain(published).collect();
    let head = design::section_head(
        id("forge-details-comments"),
        say!(line_comments),
        ladder,
        theme,
    )
    .children((!all.is_empty()).then(|| all.len().to_string()))
    .into_any_element();
    if all.is_empty() {
        let none = parts::quiet(
            id("forge-details-comments-none"),
            say!(nobody_has_written_on_line),
            ladder,
            theme,
        );
        return vec![head, none.into_any_element()];
    }
    let rows = all.into_iter().enumerate().map(|(at, (path, line))| {
        let open = cx.listener(move |forge, _: &ClickEvent, _, cx| {
            forge.open_file_comment(path.clone(), cx)
        });
        Row::data(id(format!("forge-details-comment-{at}")), line)
            .press(ladder, theme)
            .role(Role::Button)
            .focusable()
            .on_click(open)
            .into_any_element()
    });
    std::iter::once(head).chain(rows).collect()
}

// --------------------------------------------------------------- Actions

/// What an open change offers behind ⋮ (`Sheet`): Edit to its author,
/// Close to a writer, Copy link to all. Close asks again on the sheet
/// itself (the Expo app's `Dialog`): "Close for good".
pub(super) fn actions_sheet(
    forge: &Forge,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let dismiss = cx.listener(|forge, _: &(), _, cx| forge.close_sheet(cx));
    let asking = forge.closing.is_some() && forge.open_change_key() == forge.closing;
    let body = match asking {
        true => close_for_good(forge, cx, ladder, theme),
        false => actions(forge, cx, ladder, theme),
    };
    design::sheet(
        id("forge-change-actions-sheet"),
        say!(actions),
        ladder,
        theme,
    )
    .on_dismiss(dismiss)
    .child(body)
    .into_any_element()
}

fn actions(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Div {
    let Some((change, ..)) = forge.change() else {
        return div();
    };
    let open = change.state == ChangeState::Open;
    let edits = forge.may_edit_change();
    let edit = cx.listener(|forge, _: &ClickEvent, window, cx| {
        forge.close_sheet(cx);
        forge.start_edit(window, cx);
    });
    let close = cx.listener(|forge, _: &ClickEvent, _, cx| forge.ask_to_close(cx));
    // nothing to copy while no chain is known: the row waits for one
    let repo = forge.repo_name();
    let number = change.n.to_string();
    let segments: Vec<&str> = forge_contract::repo_segments(&repo)
        .into_iter()
        .chain([number.as_str()])
        .collect();
    let copy = forge.link(forge.program(), &segments).map(|link| {
        let copy = cx.listener(move |forge, _: &ClickEvent, _, cx| {
            forge.copy(link.clone(), ACTIONS_BUTTON, cx);
            forge.close_sheet(cx);
        });
        design::sheet_row(
            id("forge-change-copy-link"),
            say!(copy_link),
            ladder,
            theme,
            copy,
        )
        .icon("link")
    });
    div()
        .flex()
        .flex_col()
        .children((open && edits).then(|| {
            design::sheet_row(id("forge-change-edit"), say!(edit), ladder, theme, edit)
                .icon("pencil")
        }))
        .children((open && forge.may_close_change()).then(|| {
            design::sheet_row(id("forge-change-close"), say!(close), ladder, theme, close)
                .named(say!(close_this_change))
                .icon("x")
                .danger()
        }))
        .children(copy)
}

fn close_for_good(forge: &Forge, cx: &mut Context<Forge>, ladder: &Ladder, theme: &Theme) -> Div {
    let head = design::sheet_title(id("forge-close-head"), say!(close_for_good), ladder, theme)
        .child(
            div()
                .text_type(ladder.small)
                .text_color(theme.muted)
                .child(say!(closing_is_final_closed_change)),
        );
    div().flex().flex_col().child(head).child(
        crate::ui::change::close_for_good(forge, cx, theme, ladder)
            .px(design::space::BLOCK)
            .py(design::space::SM),
    )
}

fn checks(
    forge: &Forge,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Forge>,
) -> Vec<AnyElement> {
    let groups = forge.check_groups();
    if groups.is_empty() {
        return Vec::new();
    }
    let mut drawn = vec![
        design::section_head(
            id("forge-checks-title"),
            say!(checks).to_owned(),
            ladder,
            theme,
        )
        .into_any_element(),
    ];
    for group in &groups {
        let key = "head";
        let head = div()
            .id(id(format!("forge-checks-{key}")))
            .flex()
            .items_center()
            .gap(design::space::SM)
            .px(design::space::BLOCK)
            .pt(design::space::MD)
            .child(
                parts::caption(words::checked_on(&group.commit), ladder, theme)
                    .font_family(design::fonts::FAMILY_MONO),
            );
        drawn.push(head.into_any_element());
        let Some(query) = forge.statuses_query(&group.commit) else {
            continue;
        };
        let said = |suffix: &str, text: String| {
            parts::quiet(
                id(format!("forge-checks-{key}-{suffix}")),
                text,
                ladder,
                theme,
            )
            .into_any_element()
        };
        match forge.stage(&query) {
            Stage::Loading => drawn.push(
                words::READING_CHECKS
                    .drawn(id(format!("forge-checks-{key}-loading")), ladder, theme)
                    .into_any_element(),
            ),
            Stage::Failed(refusal) => {
                let look = (ladder, theme);
                drawn.push(parts::refused(&query, "forge-checks", refusal, cx, look));
            }
            Stage::Ready(Reply::Statuses { page, .. }) if page.items.is_empty() => {
                let unsaid = forge.ci_shown().is_none();
                drawn.extend(
                    unsaid.then(|| said("none", say!(nothing_has_reported_on_this).to_owned())),
                );
            }
            Stage::Ready(Reply::Statuses { page, .. }) => {
                let segments =
                    segments::render(forge, &group.commit, &page.items, ladder, theme, cx);
                let segments = segments
                    .px(design::space::BLOCK)
                    .py(design::space::LG)
                    .border_b_1()
                    .border_color(theme.border);
                drawn.push(segments.into_any_element());
                drawn.extend(page.items.iter().map(|status| {
                    let log = forge.check_log(status);
                    let reporter = forge.principal_name(&status.reporter);
                    let row_id = format!("forge-check-{key}-{reporter}-{}", status.context);
                    let state = parts::badge(
                        id(format!("{row_id}-state")),
                        design::capital(status.state.word()),
                        check_tint(&status.state),
                        ladder,
                        theme,
                    );
                    let mark = check_mark(
                        forge,
                        &group.commit,
                        &row_id,
                        &status.state,
                        ladder,
                        theme,
                        cx,
                    );
                    let row = Row::titled(id(row_id), words::reported(&reporter, &status.context))
                        .lead(mark)
                        .tail(state);
                    let row = match words::check_caption(status, log.is_some()) {
                        Some(caption) => row.caption(
                            parts::caption(caption, ladder, theme)
                                .font_family(design::fonts::FAMILY_MONO),
                        ),
                        None => row,
                    };
                    let said = words::check_said(status, &reporter, log.is_some());
                    let Some(log) = log else {
                        let row = row.draw(ladder, theme).role(Role::Label);
                        return row.aria_label(said).into_any_element();
                    };
                    let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        cx.host().open_link(&log);
                    };
                    let row = row.chevron().press(ladder, theme).role(Role::Link);
                    row.aria_label(said)
                        .aria_description(say!(open_log))
                        .focusable()
                        .on_click(open)
                        .into_any_element()
                }))
            }
            Stage::Ready(_) => {}
        }
    }
    let ci = forge.ci_shown();
    drawn.extend(ci.map(|ci| ci_line(forge, ci, cx, ladder, theme)));
    drawn
}

fn ci_line(
    forge: &Forge,
    ci: ci::Shown,
    cx: &mut Context<Forge>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let press = cx.listener(|forge, _: &ClickEvent, _, cx| forge.start_what_did_not_run(cx));
    let verb = ci.press.filter(|_| !parts::sending(forge));
    let action = verb.map(|label| {
        let look = (ladder, theme);
        parts::notice_action(id("forge-ci-start"), label, Tone::Quiet, look, press)
            .text_color(theme.foreground)
    });
    parts::notice(id("forge-ci"), ci.said, Tone::Quiet, ladder, theme)
        .children(action)
        .into_any_element()
}

fn check_tint(state: &CheckState) -> Tint {
    match state {
        CheckState::Passed => Tint::Ok,
        CheckState::Pending | CheckState::Superseded { .. } => Tint::Plain,
        CheckState::Failed | CheckState::Errored => Tint::Danger,
    }
}
