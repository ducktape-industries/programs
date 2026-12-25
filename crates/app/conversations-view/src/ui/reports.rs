//! What was reported to whoever runs the network: the reports beside the picked one under a
//! pointer, one page over the other under a finger, and the dialogs over both.
use conversations_contract::ReportRow;
use identity_contract::Standing;
use view::design::{Kind, Ladder, Nav, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful, relative};

use crate::reports::{Message, accused, place};
use crate::{Conversation, words};

const LIST: Rems = rem(272.);
const ROW: Rems = rem(48.);
const BESIDE: f32 = 560.;

type Cx<'a, 'b> = &'a mut Context<'b, Conversation>;

pub(crate) fn render(chat: &Conversation, touch: bool, cx: Cx) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &chat.layout.ladder;
    let over = chat.trust_held().get().is_open() || chat.reports.deleting;
    let picked = chat.reports.shown().filter(|_| touch);
    let back = (touch && (over || picked.is_some()))
        .then(|| cx.listener(|chat, _: &BackEvent, _, cx| chat.reports_back(cx)));
    let screen = match (touch, picked) {
        (true, Some(row)) => {
            let nav = Nav::back(
                1,
                cx.listener(|chat, _: &ClickEvent, _, cx| chat.reports_back(cx)),
            );
            let body = detail(chat, row, cx, ladder, &theme);
            design::page("report", title(chat, row), nav, ladder, &theme)
                .child(body)
                .into_any_element()
        }
        (true, None) => framed(list(chat, cx, ladder, &theme), ladder, &theme),
        (false, _) => framed(beside(chat, cx, ladder, &theme), ladder, &theme),
    };
    let screen = div()
        .id("chat-root")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .role(Role::Group)
        .aria_label(words::REPORTS)
        .child(screen)
        .child(chat.reports.results.told(cx))
        .children(trust_view::told(chat.trust_held(), cx))
        .into_any_element();
    let screen = with_delete(chat, screen, cx, ladder, &theme);
    let screen = crate::trust::over(chat, screen, ladder, &theme, cx);
    div()
        .id("chat")
        .size_full()
        .when_some(back, |root, back| root.on_back(back))
        .child(screen)
        .into_any_element()
}

fn framed(body: AnyElement, ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::page("reports", words::REPORTS, Nav::Child, ladder, theme)
        .child(body)
        .into_any_element()
}

fn beside(chat: &Conversation, cx: Cx, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let Some(row) = chat.reports.shown() else {
        return list(chat, cx, ladder, theme);
    };
    let is_beside = cx.measure(|size| size.width >= px(BESIDE));
    let list = div()
        .id("reports-list")
        .flex_none()
        .flex()
        .flex_col()
        .border_color(theme.border)
        .child(list(chat, cx, ladder, theme));
    let list = match is_beside {
        true => list.w(LIST).h_full().border_r_1(),
        false => list.w_full().h(relative(0.4)).border_b_1(),
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .when(!is_beside, |both| both.flex_col())
        .child(list)
        .child(detail(chat, row, cx, ladder, theme))
        .into_any_element()
}

fn list(chat: &Conversation, cx: Cx, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let reading = || {
        design::waiting("reports-reading", words::READING_REPORTS, theme)
            .p(space::BLOCK)
            .into_any_element()
    };
    let Some(pages) = chat.reports.pages() else {
        return reading();
    };
    if let Some(refusal) = pages.failed() {
        let retry = cx.listener(|chat, _: &ClickEvent, _, cx| chat.read_reports_again(cx));
        return design::refused("reports", design::sentence(refusal), ladder, theme, retry)
            .into_any_element();
    }
    if pages.is_loading() {
        return reading();
    }
    if pages.rows().is_empty() {
        let network = trust_view::network(&chat.session.chain_id);
        let says = words::no_reports(network);
        return design::empty_state(
            "reports-none",
            "flag",
            words::NO_REPORTS,
            says,
            ladder,
            theme,
        )
        .into_any_element();
    }
    let (ladder, theme) = (*ladder, *theme);
    let walked = design::composite("reports-walked", Role::ListBox, words::REPORTS)
        .active(chat.reports.walked_to(), pages.count())
        .track_scroll(&chat.reports.scroll)
        .on_move(
            cx.processor(|chat: &mut Conversation, index: usize, _, cx| {
                chat.walk_to_report(index, cx);
            }),
        )
        .on_press(
            cx.listener(|chat: &mut Conversation, press: &design::Press, _, cx| {
                chat.pick_report(press.index, cx);
            }),
        );
    let items = walked.items().goes_on(pages.goes_on());
    let rows = cx.processor(
        move |chat: &mut Conversation, range: std::ops::Range<usize>, _, _| {
            chat.show_reports(range.clone());
            let chat = &*chat;
            range
                .map(|index| line(chat, index, &items, &ladder, &theme))
                .collect::<Vec<_>>()
        },
    );
    let rows = uniform_list("reports-rows", pages.count(), rows)
        .track_scroll(&chat.reports.scroll)
        .flex_1()
        .min_h_0();
    design::focus_shown(walked.build(), &theme, |style| style)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(rows)
        .into_any_element()
}

fn line(
    chat: &Conversation,
    index: usize,
    items: &design::Items,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let tall = match ladder.touch {
        true => ladder.row_tall,
        false => ROW,
    };
    let row = (chat.reports.pages()).and_then(|pages| pages.rows().get(index));
    let Some(row) = row else {
        return design::row("reports-more", ladder, theme)
            .h(tall)
            .child(design::quiet(words::READING_REPORTS, theme));
    };
    let number = row.number;
    let new = row.settled.is_none();
    let title = title(chat, row);
    let by = chat.called(row.by);
    let caption = format!("{by} · {}", chat.reports.ago(row.time));
    let (word, ink, under) = match new {
        true => (words::NEW, theme.warning, theme.warning_soft),
        false => (words::SETTLED, theme.muted, theme.surface_raised),
    };
    let ago = chat.reports.ago_in_words(row.time);
    let heard = words::report_heard(&title, word, &by, &ago);
    let named = design::row_title(title.clone(), ladder, theme)
        .when(new, |title| title.font_weight(FontWeight::MEDIUM));
    let picked = !ladder.touch && chat.reports.shown().is_some_and(|row| row.number == number);
    let hover = theme.surface_raised;
    let line = design::row(format!("report-{number}"), ladder, theme)
        .h(tall)
        .aria_label(heard)
        .aria_selected(picked)
        .cursor_pointer()
        .when(picked | chat.reports.is_walked(number), |line| {
            line.bg(theme.surface_raised)
        })
        .when(!ladder.touch, |line| {
            line.hover(move |style| style.bg(hover))
        })
        .child(
            design::row_words(named).child(
                design::one_line(div(), ladder)
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(caption),
            ),
        )
        .child(design::badge(
            format!("report-{number}-state"),
            word,
            ladder,
            ink,
            under,
        ));
    items.item(index, design::pressed(line, ladder), Role::ListBoxOption)
}

fn title(chat: &Conversation, row: &ReportRow) -> String {
    let sealed = row.text.as_deref() == Some(conversations_contract::SEALED);
    let author = row.author.as_ref();
    match (row.seq, accused(row), author) {
        (Some(_), _, _) if sealed => "Message in a sealed conversation".to_owned(),
        (Some(_), Some(account), _) => format!("Message by {}", chat.called(account)),
        (Some(_), None, Some(author)) => format!("Message by {}", chat.names().author(author)),
        (Some(_), None, None) => "Message".to_owned(),
        (None, Some(account), _) => format!("Account {}", chat.called(account)),
        (None, None, _) => format!("{} {}", row.resource.kind, row.resource.id),
    }
}

fn detail(
    chat: &Conversation,
    row: &ReportRow,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let by = chat.called(row.by);
    let place = place(row);
    let a_room = row.resource.program == chat_contract::PROGRAM;
    let named = chat.named(&place).filter(|_| row.seq.is_some());
    let named = named.map(|title| match a_room {
        true => format!("# {title}"),
        false => title.to_owned(),
    });
    let reported = words::reported(&by, &chat.reports.ago(row.time), named.as_deref());
    let caption = |said: String| {
        div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(said)
    };
    let head = div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .when(!ladder.touch, |head| {
            head.child(
                design::heading("report-title", title(chat, row), 2, theme)
                    .text_type(ladder.title)
                    .font_weight(FontWeight::MEDIUM),
            )
        })
        .child(caption(reported).id("report-by"));
    let text = (row.text.as_ref())
        .map(|text| trust_view::quoted(&words::as_reported(&by), text, ladder, theme));
    let note = row.note.as_ref().map(|note| {
        div()
            .id("report-note")
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(caption(words::note_of(&by)))
            .child(div().child(note.clone()))
    });
    let deleted = (chat.reports.message() == Message::Deleted && row.seq.is_some())
        .then(|| caption(words::REPORTED_DELETED.to_owned()));
    let trust = chat.trust_held().get();
    let refused = accused(row).and_then(|account| trust.problem(account));
    let problem = refused.or_else(|| {
        let undialogued = !chat.reports.deleting;
        chat.reports.problem.as_deref().filter(|_| undialogued)
    });
    let problem = problem.map(|problem| {
        design::alerted(div().id("report-refused"))
            .text_type(ladder.small)
            .text_color(theme.danger)
            .child(problem.to_owned())
    });
    div()
        .id("report-detail")
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(space::BLOCK)
        .p(match ladder.touch {
            true => space::BLOCK,
            false => space::XL,
        })
        .child(head)
        .children(text)
        .children(note)
        .children(deleted)
        .children(acts(chat, row, cx, ladder, theme))
        .children(problem)
        .child(settling(chat, row, cx, ladder, theme))
}

// Under a finger the verbs stand one over the other, the width of the page.
fn verbs(ladder: &Ladder) -> Div {
    match ladder.touch {
        true => div().flex().flex_col().gap(space::SM),
        false => div().flex().flex_wrap().gap(space::SM),
    }
}

fn acts(
    chat: &Conversation,
    row: &ReportRow,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Div> {
    let message = row.seq.map(|_| chat.reports.message());
    let someone = accused(row).filter(|account| chat.my_account() != Some(*account));
    let mut offered: Vec<AnyElement> = Vec::new();
    if message == Some(Message::Stands) {
        let open = cx.listener(|chat, _: &ClickEvent, _, cx| chat.open_reported(cx));
        offered.push(
            design::button("report-open", words::OPEN_MESSAGE, ladder, theme, open)
                .into_any_element(),
        );
    }
    if matches!(message, Some(Message::Stands | Message::Unseen)) {
        let delete = cx.listener(|chat, _: &ClickEvent, window, cx| {
            chat.reports.problem = None;
            chat.reports.deleting = true;
            window.focus("report-keep");
            cx.notify();
        });
        offered.push(
            design::button(
                "report-delete",
                words::DELETE_MESSAGE,
                ladder,
                theme,
                delete,
            )
            .kind(Kind::Danger)
            .into_any_element(),
        );
    }
    let standing = chat.reports.standing();
    if let Some((account, standing)) = someone.zip(standing) {
        let name = chat.called(account);
        offered.extend(standing_verb(standing, &name, cx, ladder, theme));
    }
    let any = !offered.is_empty();
    any.then(|| verbs(ladder).children(offered))
}

fn standing_verb(
    standing: Standing,
    name: &str,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    match standing {
        Standing::Active => {
            let suspend = cx.listener(|chat, _: &ClickEvent, window, cx| {
                chat.suspend_reported(window, cx);
            });
            let label = trust_view::words::suspend(name);
            let button = design::button("report-suspend", label, ladder, theme, suspend);
            Some(button.kind(Kind::Danger).into_any_element())
        }
        Standing::Suspended => {
            let resume = cx.listener(|chat, _: &ClickEvent, _, cx| chat.resume_reported(cx));
            let label = trust_view::words::resume(name);
            Some(design::button("report-resume", label, ladder, theme, resume).into_any_element())
        }
        Standing::Revoked => None,
    }
}

fn settling(chat: &Conversation, row: &ReportRow, cx: Cx, ladder: &Ladder, theme: &Theme) -> Div {
    let said = |line: String| {
        div()
            .id("report-settling")
            .text_type(ladder.small)
            .text_color(theme.muted)
            .child(line)
    };
    let ruled = div()
        .pt(space::BLOCK)
        .border_t_1()
        .border_color(theme.border);
    if let Some(settled) = &row.settled {
        let line = words::settled(&chat.called(settled.by), &chat.reports.ago(settled.time));
        return ruled.child(said(line));
    }
    let settle = cx.listener(|chat, _: &ClickEvent, _, cx| chat.settle_report(cx));
    let settle = design::button("report-settle", words::MARK_SETTLED, ladder, theme, settle)
        .kind(Kind::Primary)
        .busy(chat.reports.sending && !chat.reports.deleting);
    let line = said(words::WHAT_SETTLING_DOES.to_owned());
    match ladder.touch {
        true => ruled
            .flex()
            .flex_col()
            .gap(space::MD)
            .child(settle)
            .child(line.text_center()),
        false => ruled
            .flex()
            .items_center()
            .gap(space::MD)
            .child(line.flex_1().min_w_0())
            .child(settle),
    }
}

fn with_delete(
    chat: &Conversation,
    screen: AnyElement,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let row = chat.reports.shown().filter(|_| chat.reports.deleting);
    let sending = chat.reports.sending;
    let dialog = row.map(|row| {
        let name = match (accused(row), row.author.as_ref()) {
            (Some(account), _) => chat.called(account),
            (None, Some(author)) => chat.names().author(author),
            (None, None) => String::new(),
        };
        let network = trust_view::network(&chat.session.chain_id);
        let keep = cx.listener(|chat, _: &ClickEvent, _, cx| chat.reports_back(cx));
        let keep = design::button("report-keep", words::CANCEL, ladder, theme, keep)
            .kind(Kind::Quiet)
            .enabled(!sending);
        let track = super::menu::delete_track(
            chat,
            ("report-delete-it", sending),
            cx,
            theme,
            ladder,
            Conversation::delete_reported,
        );
        let says = words::what_the_delete_does(network, &name);
        trust_view::Dialog::new("report-deleting", words::DELETE_THIS_MESSAGE, ladder, theme)
            .says(says, ladder, theme)
            .refused(
                chat.reports.problem.as_ref(),
                "report-delete-refused",
                ladder,
                theme,
            )
            .holds(design::slide_verbs(track, keep, ladder))
    });
    let dismiss = cx.listener(|chat, _: &(), _, cx| chat.reports_back(cx));
    trust_view::dialog_over("report-overlay", screen, dialog, false, theme, dismiss)
}
