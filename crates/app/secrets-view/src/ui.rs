//! What the view draws: the list beside the secret or the ask that is open on a desktop, one of
//! them at a time on a phone. It only reads.
use view::design::{self, Ladder};
use view::prelude::*;
use view::{AnyElement, Div, FontWeight, Stateful};

use crate::mine::Mine;
use crate::open::{Open, OpenSecret, Put};
use crate::read::{AskedHere, Here, Waiting};
use crate::{Making, Route, Secrets, words};

pub(crate) fn render(
    view: &Secrets,
    window: &mut Window,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &design::ladder(window.touch());
    let page_of = match (&view.open, &view.mine) {
        (Open::Secret(open), Some(_)) if ladder.touch => Some(open.get().name.clone()),
        _ => None,
    };
    let body = body(view, ladder, &theme, cx);
    let unopened = match &view.open {
        Open::Secret(open) => open.get().unopened.clone(),
        Open::Ask(_) | Open::Nothing => None,
    };
    let mut said = view.refused.clone().or(unopened).map(|said| {
        div()
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .text_color(theme.danger)
            .child(said)
    });
    let is_over = page_of.is_some() || matches!(view.route, Route::Ask(_));
    let body = match ladder.touch {
        true => phone_page(view, page_of, ladder, &theme, cx)
            .children(said.take())
            .child(
                div()
                    .id("secrets-page-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .into_any_element(),
        false => body,
    };
    let back = cx.listener(|view: &mut Secrets, _: &BackEvent, _, cx| view.step_back(cx));
    let pops = is_over && view.visits.pops(view.route.depth());
    div()
        .id("secrets")
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .when(pops, |root| root.on_back(back))
        .children(said)
        .child(body)
}

fn phone_page(
    view: &Secrets,
    page_of: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> design::Page {
    let back = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.step_back(cx));
    let over_the_list = match view.visits.landed_on(view.route.depth()) {
        true => {
            let show = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.show_list(cx));
            design::Nav::landed(1, back, words::NAME, show)
        }
        false => design::Nav::back(1, back),
    };
    let (title, nav) = match (page_of, &view.route) {
        (Some(name), _) => (name, over_the_list),
        (None, Route::Ask(_)) => (words::NAME.to_owned(), over_the_list),
        (None, Route::List | Route::Secret { .. }) => (words::NAME.to_owned(), design::Nav::Child),
    };
    design::page("secrets-page", title, nav, ladder, theme)
}

fn reading(theme: &Theme) -> AnyElement {
    div()
        .p(design::space::BLOCK)
        .child(design::waiting("secrets-reading", words::READING, theme))
        .into_any_element()
}

fn body(view: &Secrets, ladder: &Ladder, theme: &Theme, cx: &mut Context<Secrets>) -> AnyElement {
    let empty = |id: &'static str, title: &str, hint: &str| {
        design::empty_state(id, "lock", title.to_owned(), hint.to_owned(), ladder, theme)
            .into_any_element()
    };
    let Some(mine) = &view.mine else {
        return match view.reader {
            Some(_) => empty(
                "secrets-signed-out",
                words::SIGNED_OUT,
                words::SIGNED_OUT_HINT,
            ),
            None => reading(theme),
        };
    };
    let mine = mine.get();
    let listed = mine.listed.failed().is_none() && !mine.listed.is_loading();
    let list_stands_beside = listed && !ladder.touch;
    if let Open::Ask(open) = &view.open {
        let open = open.get();
        let ask = match (mine.waiting.ready(), mine.waiting.failed()) {
            (Some(waiting), _) => match waiting.iter().find(|waiting| waiting.id == open.id) {
                Some(waiting) => div()
                    .p(design::space::BLOCK)
                    .child(ask_card(view, waiting, Some(&open.put), ladder, theme, cx))
                    .into_any_element(),
                None => empty("ask-gone", words::NO_ASK, words::NO_ASK_HINT),
            },
            (None, Some(refusal)) => empty("ask-unread", words::WAITING_UNREAD, &refusal.message),
            (None, None) => reading(theme),
        };
        return match list_stands_beside {
            true => beside_the_list(view, &mine, ask, ladder, theme, cx),
            false => ask,
        };
    }
    if let Some(refusal) = mine.listed.failed() {
        return empty("secrets-unread", words::UNREAD, &refusal.message);
    }
    if mine.listed.is_loading() {
        return reading(theme);
    }
    let detail = match &view.open {
        Open::Secret(open) => {
            let held = open.get();
            match (held.row.ready(), held.row.failed()) {
                (Some(Some(row)), _) => {
                    let secret = Shown {
                        open: &held,
                        entity: open,
                        label: &row.label,
                        mine: &mine,
                    };
                    detail_pane(view, &secret, ladder, theme, cx).into_any_element()
                }
                (Some(None), _) => empty("secret-gone", words::NO_SECRET, words::NO_SECRET_HINT),
                (None, Some(refusal)) => empty("secret-unread", words::UNREAD, &refusal.message),
                (None, None) => reading(theme),
            }
        }
        Open::Ask(_) | Open::Nothing if mine.listed.rows().is_empty() => {
            empty("secrets-none", words::NONE_YET, words::NONE_YET_HINT)
        }
        Open::Ask(_) | Open::Nothing => empty("secrets-pick", words::PICK, words::PICK_HINT),
    };
    match (ladder.touch, &view.open) {
        (true, Open::Secret(_)) => detail,
        (true, Open::Ask(_) | Open::Nothing) => {
            list_pane(view, &mine, ladder, theme, cx).into_any_element()
        }
        (false, _) => beside_the_list(view, &mine, detail, ladder, theme, cx),
    }
}

fn beside_the_list(
    view: &Secrets,
    mine: &Mine,
    opened: AnyElement,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> AnyElement {
    div()
        .size_full()
        .flex()
        .child(list_pane(view, mine, ladder, theme, cx))
        .child(div().flex_1().min_w_0().child(opened))
        .into_any_element()
}

fn field(id: &'static str, text: &TextField, hint: &str, ladder: &Ladder, theme: &Theme) -> Input {
    design::field_box(Input::new(id, text, hint), ladder, theme)
}

fn list_pane(
    view: &Secrets,
    mine: &Mine,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let mut list = div()
        .id("secrets-list")
        .flex()
        .flex_col()
        .map(|list| match ladder.touch {
            true => list.w_full().min_h_full(),
            false => list
                .w(design::widths::SIDE)
                .h_full()
                .overflow_y_scroll()
                .bg(theme.sidebar),
        })
        .child(design::section_head(
            "secrets-yours",
            words::YOURS,
            ladder,
            theme,
        ));
    if mine.listed.rows().is_empty() {
        list = list.child(design::quiet(words::NONE_YET_HINT, theme).px(design::space::BLOCK));
    }
    let open = match &view.route {
        Route::Secret { name, .. } => Some(name.as_str()),
        Route::List | Route::Ask(_) => None,
    };
    for listed in mine.listed.rows() {
        let name = listed.name.clone();
        let pick = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
            view.select(name.clone(), cx)
        });
        let selected = open == Some(listed.name.as_str());
        let row = design::row(
            SharedString::from(format!("secret-{}", listed.name)),
            ladder,
            theme,
        )
        .role(Role::Button)
        .aria_label(listed.name.clone())
        .focusable()
        .cursor_pointer()
        .when(selected, |row| row.bg(theme.sidebar_raised))
        .on_click(pick)
        .child(design::row_title(listed.name.clone(), ladder, theme))
        .child(design::row_caption(listed.label.clone(), ladder, theme));
        list = list.child(row);
    }
    if mine.listed.goes_on() {
        let refused = (mine.listed.refused()).map(|refusal| {
            let said = words::unread(words::MORE_UNREAD, &refusal.message);
            div()
                .text_color(theme.danger)
                .px(design::space::BLOCK)
                .child(said)
        });
        let said = match mine.listed.is_reading_more() {
            true => words::READING_MORE,
            false => words::MORE,
        };
        let more = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.more(cx));
        list = list.children(refused).child(
            design::pressed(design::row("secrets-more", ladder, theme), ladder)
                .role(Role::Button)
                .aria_label(said)
                .focusable()
                .cursor_pointer()
                .on_click(more)
                .child(design::row_title(said, ladder, theme).text_color(theme.muted)),
        );
    }
    list.child(div().flex_1())
        .child(new_secret(view, ladder, theme, cx))
}

fn new_secret(view: &Secrets, ladder: &Ladder, theme: &Theme, cx: &mut Context<Secrets>) -> Div {
    let Some(Making { name, label }) = &view.form else {
        let start = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.start_form(cx));
        return div().p(design::space::BLOCK).child(
            design::button("secret-new", words::NEW, ladder, theme, start)
                .kind(design::Kind::Outline),
        );
    };
    let make = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.make(cx));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::BLOCK)
        .child(field(
            "secret-new-name",
            name,
            words::NEW_NAME,
            ladder,
            theme,
        ))
        .child(field(
            "secret-new-label",
            label,
            words::NEW_LABEL,
            ladder,
            theme,
        ))
        .child(
            design::button("secret-make", words::MAKE, ladder, theme, make)
                .kind(design::Kind::Primary)
                .busy(view.out.is_some()),
        )
}

struct Shown<'a> {
    open: &'a OpenSecret,
    entity: &'a Entity<OpenSecret>,
    label: &'a str,
    mine: &'a Mine,
}

fn detail_pane(
    view: &Secrets,
    secret: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let open = secret.open;
    let heading =
        (!ladder.touch).then(|| design::heading("secret-name", open.name.clone(), 1, theme));
    let danger = |said: String| div().text_color(theme.danger).child(said);
    let waiting = secret.mine.waits_for(&open.name);
    let lost = waiting.iter().any(|waiting| waiting.lost);
    let mut pane = div()
        .id("secret-detail")
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .children(heading)
        .child(design::quiet(secret.label.to_owned(), theme))
        .children(kept_badge(open, ladder, theme));
    if let Some(refusal) = open.value.failed() {
        pane = pane.child(danger(words::unread(words::VALUE_UNREAD, &refusal.message)));
    }
    let untaken = open.value.ready().and_then(|value| value.untaken.as_ref());
    pane = pane
        .children(untaken.map(|why| danger(words::untaken(why))))
        .child(value_box(
            view, &open.name, &open.put, lost, ladder, theme, cx,
        ));
    let unread = secret.mine.waiting.failed();
    if unread.is_some() || !waiting.is_empty() {
        pane = pane
            .child(design::section_head("secret-waiting", words::WAITING, ladder, theme).px_0());
    }
    if let Some(refusal) = unread {
        pane = pane.child(danger(words::unread(
            words::WAITING_UNREAD,
            &refusal.message,
        )));
    }
    for waiting in &waiting {
        pane = pane.child(ask_card(view, waiting, None, ladder, theme, cx));
    }
    pane.child(design::section_head("secret-here", words::HERE, ladder, theme).px_0())
        .child(here_box(view, secret, ladder, theme, cx))
}

fn verb(ladder: &Ladder) -> Div {
    let row = div().flex();
    match ladder.touch {
        true => row.flex_col(),
        false => row,
    }
}

fn kept_badge(open: &OpenSecret, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let value = open.value.ready()?;
    let (kept, tone, soft) = match (value.waiting.is_some(), value.held.is_some()) {
        (true, _) => (words::TAKING, theme.warning, theme.warning_soft),
        (false, true) => (words::KEPT, theme.success, theme.success_soft),
        (false, false) => (words::NO_VALUE, theme.warning, theme.warning_soft),
    };
    Some(design::badge("secret-kept", kept, ladder, tone, soft).self_start())
}

fn value_box(
    view: &Secrets,
    name: &str,
    put: &Entity<Put>,
    lost: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let held = put.get();
    if !(held.is_open | lost) {
        let put = put.clone();
        let start = cx.listener(move |_: &mut Secrets, _: &ClickEvent, _, cx| {
            put.update(cx, Put::start);
        });
        return verb(ladder).child(
            design::button("secret-put-new", words::PUT_NEW, ladder, theme, start)
                .kind(design::Kind::Outline),
        );
    }
    let busy = view.out.is_some();
    let (named, typed) = (name.to_owned(), put.clone());
    let press = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
        view.put(named.clone(), typed.clone(), cx)
    });
    let (named, typed) = (name.to_owned(), put.clone());
    let submit = cx.listener(move |view: &mut Secrets, _: &(), _, cx| {
        view.put(named.clone(), typed.clone(), cx)
    });
    let row = div()
        .flex()
        .gap(design::space::XS)
        .child(
            field("secret-value", &held.typed, words::VALUE, ladder, theme)
                .secure(true)
                .flex_1()
                .disabled(busy)
                .on_submit(submit),
        )
        .child(
            design::button("secret-put", words::PUT, ladder, theme, press)
                .kind(design::Kind::Primary)
                .busy(busy),
        );
    if lost {
        return row;
    }
    let put = put.clone();
    let cancel = cx.listener(move |_: &mut Secrets, _: &ClickEvent, _, cx| {
        put.update(cx, Put::close);
    });
    row.child(
        design::button("secret-put-cancel", words::CANCEL, ladder, theme, cancel)
            .kind(design::Kind::Quiet),
    )
}

fn ask_card(
    view: &Secrets,
    waiting: &Waiting,
    put: Option<&Entity<Put>>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let who = waiting
        .asker
        .map(|asker| view.named(asker))
        .unwrap_or_default();
    let title = match waiting.lost {
        true => words::put_again(&waiting.name),
        false => words::asks_here(&who, &waiting.name),
    };
    let lost = waiting.lost.then(|| {
        design::badge(
            SharedString::from(format!("ask-{}-lost", waiting.id)),
            words::LOST,
            ladder,
            theme.warning,
            theme.warning_soft,
        )
        .self_start()
    });
    let put = put.filter(|_| waiting.lost);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .children(lost)
        .children(put.map(|put| value_box(view, &waiting.name, put, true, ladder, theme, cx)))
        .child(design::quiet(words::ANSWER_IN_APPROVALS, theme))
}

fn here_box(
    view: &Secrets,
    secret: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let here = &secret.mine.here;
    let Some(asked) = here.ready() else {
        let words = match here.failed() {
            Some(refusal) => words::unread(words::HERE_UNREAD, &refusal.message),
            None => words::READING.to_owned(),
        };
        return div().child(design::quiet(words, theme));
    };
    let busy = view.out.is_some();
    let name = &secret.open.name;
    let Some(AskedHere { id, state, .. }) = asked.iter().find(|asked| asked.name == *name) else {
        let named = name.clone();
        let ask = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
            view.ask_here(named.clone(), cx)
        });
        return verb(ladder).child(
            design::button("secret-ask-here", words::ASK_HERE, ladder, theme, ask)
                .kind(design::Kind::Outline)
                .busy(busy),
        );
    };
    let id = *id;
    let open = secret.entity.clone();
    let done = cx
        .listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.done(id, open.clone(), cx));
    let done = design::button(
        SharedString::from(format!("here-{id}-done")),
        words::DONE,
        ladder,
        theme,
        done,
    )
    .kind(design::Kind::Primary)
    .busy(busy);
    let column = div().flex().flex_col().gap(design::space::XS);
    match state {
        Here::Asked => div().child(design::quiet(words::ASKED_HERE, theme)),
        Here::Approved => div().child(design::quiet(words::APPROVED_HERE, theme)),
        Here::Failed(why) => column
            .child(
                div()
                    .text_color(theme.danger)
                    .child(words::failed_here(why)),
            )
            .child(done),
        Here::Declined => column
            .child(design::quiet(words::DECLINED_HERE, theme))
            .child(done),
        Here::Answered(sealed) => column
            .children(delivered(secret, id, sealed, ladder, theme, cx))
            .child(design::quiet(words::ONLY_HERE, theme))
            .child(done),
    }
}

fn delivered(
    secret: &Shown,
    id: u64,
    sealed: &[u8],
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> [Div; 2] {
    let shown = (secret.open.shown.as_ref())
        .filter(|(shown, _)| *shown == id)
        .map(|(_, value)| value.clone());
    let masked = shown.unwrap_or_else(|| "•••• •••• •••• ••••".to_owned());
    let value = div()
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(design::mono(masked));
    let verbs = [("show", words::SHOW, false), ("copy", words::COPY, true)];
    let verbs = verbs.map(|(verb, said, copy)| {
        let (open, sealed) = (secret.entity.clone(), sealed.to_vec());
        let press = cx.listener(move |_: &mut Secrets, _: &ClickEvent, _, cx| {
            open.update(cx, |open, cx| open.show(id, sealed.clone(), copy, cx));
        });
        let id = SharedString::from(format!("here-{id}-{verb}"));
        design::button(id, said, ladder, theme, press).kind(design::Kind::Outline)
    });
    let verbs = div().flex().gap(design::space::XS).children(verbs);
    [value, verbs]
}
