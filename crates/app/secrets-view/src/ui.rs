//! What the view draws: the list beside the secret or the ask that is open, or one of them at a
//! time on a phone and in a pane too narrow for both. It only reads.
use view::design::{self, Ladder, Presses, Stand};
use view::prelude::*;
use view::{AnyElement, Div, FontWeight, Paged, Rems, Stateful};

use crate::mine::Mine;
use crate::open::{COPY, Kept, Open, OpenSecret, PUT_NEW, Put};
use crate::read::{AskedHere, Here, Listed, Waiting};
use crate::{Making, Route, Secrets, whom, words};

const LIST: &str = "secrets-rows";
const SHARED: &str = "shared-rows";
const NEW: &str = "secret-new";
const NEW_NAME: &str = "secret-new-name";
const VALUE: &str = "secret-value";
const LIST_W: Rems = design::widths::SIDE;
const DETAIL_KEEPS: Rems = design::rem(240.);

pub(crate) fn is_by_keys(pressed: &ClickEvent) -> bool {
    matches!(pressed, ClickEvent::Keyboard(_))
}

pub(crate) fn render(
    view: &Secrets,
    window: &mut Window,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &window.ladder();
    let one = cx.rem_size();
    let has_room = cx.measure(move |size| {
        let (keeps, side) = (LIST_W.to_pixels(one), DETAIL_KEEPS.to_pixels(one));
        design::docks(size.width.into(), keeps.into(), side.into())
    });
    let alone = ladder.touch | !has_room;
    let page_of = match (&view.open, &view.mine) {
        (Open::Secret(open), Some(_)) if alone => Some(open.get().name.clone()),
        _ => None,
    };
    let body = body(view, alone, ladder, &theme, cx);
    let unopened = match &view.open {
        Open::Secret(open) => open.get().unopened.clone(),
        Open::Ask(_) | Open::Nothing => None,
    };
    let mut said = view.refused.clone().or(unopened).map(|said| {
        let line = div()
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .text_color(theme.danger);
        let dismiss = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.dismiss_refused(cx));
        let (id, words) = ("secrets-refused", said.clone());
        design::goes_line(id, words, said, line, ladder, &theme, dismiss)
    });
    let is_over = page_of.is_some() || matches!(view.route, Route::Ask(_));
    let body = match alone {
        true => page_alone(view, page_of, ladder, &theme, cx)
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
    let root = div()
        .id("secrets")
        .role(Role::Group)
        .aria_label(say!(secrets));
    view.keys
        .ends_at_an_act(root, |view| &mut view.keys, cx)
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .when(pops, |root| root.on_back(back))
        .children(said)
        .child(body)
        .children(view.tells(cx))
}

fn page_alone(
    view: &Secrets,
    page_of: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> design::Page {
    let back = cx.listener(|view: &mut Secrets, pressed: &ClickEvent, window, cx| {
        let list = view.list_of_the_open_one();
        view.step_back(cx);
        let lists = view.mine.as_ref().is_some_and(|mine| match list {
            SHARED => !mine.get().shared.rows().is_empty(),
            _ => !mine.get().listed.rows().is_empty(),
        });
        if lists & is_by_keys(pressed) & (view.route == Route::List) {
            window.focus(list);
        }
    });
    let over_the_list = match view.visits.landed_on(view.route.depth()) {
        true => {
            let show = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.show_list(cx));
            design::Nav::landed(1, back, say!(secrets), show)
        }
        false => design::Nav::back(1, back),
    };
    let (title, nav) = match (page_of, &view.route) {
        (Some(name), _) => (name, over_the_list),
        (None, Route::Ask(_)) => (say!(secrets).to_owned(), over_the_list),
        (None, Route::List | Route::Secret { .. }) => {
            (say!(secrets).to_owned(), design::Nav::Child)
        }
    };
    design::page("secrets-page", title, nav, ladder, theme)
}

impl Secrets {
    fn list_of_the_open_one(&self) -> &'static str {
        match &self.route {
            Route::Secret { owner, .. } if self.is_another(*owner) => SHARED,
            Route::Secret { .. } | Route::Ask(_) | Route::List => LIST,
        }
    }
}

fn refused(
    id: &str,
    what: &str,
    refusal: &Error,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let why = words::unread(what, &refusal.message);
    design::refused(id, why, ladder, theme, retry)
}

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) fn asks<T: 'static>(
    of: &Entity<T>,
    read: fn(&mut T, &mut Context<T>),
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<T> {
    let of = of.clone();
    move |_, _, cx| of.update(cx, read)
}

fn list_to_come(ladder: &Ladder, theme: &Theme) -> AnyElement {
    let list = design::coming("secrets-reading", say!(reading), ladder, theme);
    let list = list.rows(design::Lead::Icon, design::placeholder::PAGE);
    list.build().into_any_element()
}

fn secret_to_come(ladder: &Ladder, theme: &Theme) -> AnyElement {
    let secret = design::coming("secrets-reading", say!(reading), ladder, theme);
    let secret = secret.head(design::Lead::Nothing);
    let secret = secret.facts(design::placeholder::ROWS);
    secret.build().into_any_element()
}

fn body(
    view: &Secrets,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> AnyElement {
    let empty = |id: &'static str, title: &str, hint: &str| {
        design::empty_state(id, "lock", title.to_owned(), hint.to_owned(), ladder, theme)
            .into_any_element()
    };
    let Some(owned) = &view.mine else {
        return match view.reader {
            Some(_) => empty(
                "secrets-signed-out",
                say!(sign_in_to_keep_secrets),
                say!(secret_belongs_to_account_that),
            ),
            None => list_to_come(ladder, theme),
        };
    };
    let mine = owned.get();
    let listed = mine.listed.failed().is_none() && !mine.listed.is_loading();
    let list_stands_beside = listed & !alone;
    if let Open::Ask(open) = &view.open {
        let open = open.get();
        let ask = match (mine.waiting.ready(), mine.waiting.failed()) {
            (Some(waiting), _) => match waiting.iter().find(|waiting| waiting.id == open.id) {
                Some(waiting) => div()
                    .p(design::space::BLOCK)
                    .child(ask_card(view, waiting, Some(&open.put), ladder, theme, cx))
                    .into_any_element(),
                None => empty(
                    "ask-gone",
                    say!(this_ask_is_answered_or),
                    say!(its_asker_closed_it_or),
                ),
            },
            (None, Some(refusal)) => {
                let retry = asks(owned, Mine::read_waiting);
                let unread = say!(what_waits_for_you_did);
                refused("ask", unread, refusal, retry, ladder, theme).into_any_element()
            }
            (None, None) => secret_to_come(ladder, theme),
        };
        return match list_stands_beside {
            true => beside_the_list(view, &mine, ask, ladder, theme, cx),
            false => ask,
        };
    }
    if let Some(refusal) = mine.listed.failed() {
        let retry = asks(owned, Mine::read_listed);
        let refused = refused(
            "secrets",
            say!(your_secrets_did_not_read),
            refusal,
            retry,
            ladder,
            theme,
        );
        return refused.into_any_element();
    }
    if mine.listed.is_loading() {
        return list_to_come(ladder, theme);
    }
    let detail = match &view.open {
        Open::Secret(open) => {
            let held = open.get();
            let from = view.owner_named(&held);
            let row = held.row.ready().map(Option::as_ref);
            let not_shared = |owner: &str| {
                let hint = words::not_shared_hint(owner);
                empty("secret-not-shared", &words::not_shared(&held.name), &hint)
            };
            match (row, held.row.failed()) {
                (Some(Some(_)), _) if held.is_value_awaited() => secret_to_come(ladder, theme),
                (Some(Some(row)), _) => {
                    let secret = Shown {
                        open: &held,
                        entity: open,
                        label: &row.label,
                        from: from.as_deref(),
                        mine: &mine,
                        owned,
                    };
                    match (&from, held.may.ready(), held.may.failed()) {
                        (None, _, _) => {
                            detail_pane(view, &secret, alone, ladder, theme, cx).into_any_element()
                        }
                        (Some(_), Some(true), _) => {
                            shared_pane(view, &secret, alone, ladder, theme, cx).into_any_element()
                        }
                        (Some(owner), Some(false), _) => not_shared(owner),
                        (Some(_), None, Some(refusal)) => {
                            let retry = asks(open, OpenSecret::read_may);
                            let unread = say!(whether_you_can_open_this);
                            refused("secret-may", unread, refusal, retry, ladder, theme)
                                .into_any_element()
                        }
                        (Some(_), None, None) => secret_to_come(ladder, theme),
                    }
                }
                (Some(None), _) => match &from {
                    Some(owner) => not_shared(owner),
                    None => empty(
                        "secret-gone",
                        say!(you_have_no_secret_of),
                        say!(it_was_removed_or_never),
                    ),
                },
                (None, Some(refusal)) => {
                    let retry = asks(open, OpenSecret::read_row);
                    refused(
                        "secret",
                        say!(this_secret_did_not_read),
                        refusal,
                        retry,
                        ladder,
                        theme,
                    )
                    .into_any_element()
                }
                (None, None) => secret_to_come(ladder, theme),
            }
        }
        Open::Ask(_) | Open::Nothing if mine.has_none() => empty(
            "secrets-none",
            say!(no_secrets_yet),
            say!(make_one_then_put_its),
        ),
        Open::Ask(_) | Open::Nothing => empty(
            "secrets-pick",
            say!(pick_secret),
            say!(its_value_and_who_can),
        ),
    };
    match (alone, &view.open) {
        (true, Open::Secret(_)) => detail,
        (true, Open::Ask(_) | Open::Nothing) => {
            list_pane(view, &mine, true, ladder, theme, cx).into_any_element()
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
        .child(list_pane(view, mine, false, ladder, theme, cx))
        .child(div().flex_1().min_w_0().child(opened))
        .into_any_element()
}

fn field(id: &'static str, text: &TextField, hint: &str, ladder: &Ladder, theme: &Theme) -> Input {
    let input = Input::new(id, text, hint).placeholder(hint);
    design::field_box(input, ladder, theme)
}

fn list_pane(
    view: &Secrets,
    mine: &Mine,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let mut list = div()
        .id("secrets-list")
        .flex()
        .flex_col()
        .map(|list| match alone {
            true => list.w_full().min_h_full(),
            false => list
                .w(LIST_W)
                .h_full()
                .overflow_y_scroll()
                .bg(theme.sidebar),
        })
        .child(design::section_head(
            "secrets-yours",
            say!(your_secrets),
            ladder,
            theme,
        ));
    if mine.listed.rows().is_empty() & alone {
        list =
            list.child(design::quiet(say!(make_one_then_put_its), theme).px(design::space::BLOCK));
    }
    let yours = Listing {
        id: LIST,
        title: say!(your_secrets),
        rows: &mine.listed,
        stand: &view.stand,
        stands: |view| &mut view.stand,
        row: |listed| format!("secret-{}", listed.name),
        more: "secrets-more",
        reads_more: Mine::more_listed,
    };
    list = list.children(yours.drawn(view, ladder, theme, cx));
    let shared = Listing {
        id: SHARED,
        title: words::SHARED.said(),
        rows: &mine.shared,
        stand: &view.shared_stand,
        stands: |view| &mut view.shared_stand,
        row: |listed| format!("shared-{}-{}", listed.owner, listed.name),
        more: "shared-more",
        reads_more: Mine::more_shared,
    };
    let unread = mine.shared.failed();
    if unread.is_some() || !mine.shared.rows().is_empty() {
        let head = design::section_head("secrets-shared", words::SHARED, ladder, theme);
        list = list.child(head);
    }
    if let (Some(refusal), Some(owned)) = (unread, &view.mine) {
        let retry = asks(owned, Mine::read_shared);
        let unread = say!(what_others_share_with_you);
        list = list.child(refused("shared", unread, refusal, retry, ladder, theme));
    }
    list.children(shared.drawn(view, ladder, theme, cx))
        .child(div().flex_1())
        .child(new_secret(view, ladder, theme, cx))
}

pub(crate) fn row_id(owner: u64, name: &str) -> SharedString {
    format!("{owner}/{name}").into()
}

/// One of the pane's two lists: the account's own secrets, or those others shared with it.
struct Listing<'a> {
    id: &'static str,
    title: &'static str,
    rows: &'a Paged<Listed, Mine>,
    stand: &'a Stand,
    stands: fn(&mut Secrets) -> &mut Stand,
    row: fn(&Listed) -> String,
    more: &'static str,
    reads_more: fn(&mut Mine, &mut Context<Mine>),
}

impl Listing<'_> {
    fn drawn(
        &self,
        view: &Secrets,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Secrets>,
    ) -> Vec<Stateful<Div>> {
        let rows = self.rows.rows();
        let held = rows.iter().map(|listed| {
            let (owner, name) = (listed.owner, listed.name.clone());
            let pick = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                view.select(owner, name.clone(), cx)
            });
            Presses::of(row_id(listed.owner, &listed.name)).press(pick)
        });
        let held: Vec<Presses> = held.collect();
        let stands = self.stands;
        let moved = cx.processor(move |view: &mut Secrets, stand: Stand, _, cx| {
            *stands(view) = stand;
            cx.notify();
        });
        let list = design::options(self.id, self.title, self.stand, held, moved);
        let (list, made) = design::partly(list, self.rows.goes_on());
        let drawn = rows.iter().enumerate().map(|(at, listed)| {
            let is_open = matches!(
                &view.route,
                Route::Secret { owner, name } if (*owner == listed.owner) & (*name == listed.name)
            );
            let caption = match view.is_another(listed.owner) {
                true => words::from_with(&view.named(listed.owner), &listed.label),
                false => listed.label.clone(),
            };
            let named = design::row_words(design::row_title(listed.name.clone(), ladder, theme))
                .when(!caption.is_empty(), |words| {
                    words.child(design::row_caption(caption.clone(), ladder, theme))
                });
            let row = design::row(SharedString::from((self.row)(listed)), ladder, theme)
                .min_h(ladder.row_tall)
                .aria_label(design::heard([listed.name.clone(), caption]))
                .when_some(view.link_to(listed.owner, &listed.name), |row, address| {
                    row.resource(address)
                })
                .when(is_open, |row| row.bg(theme.sidebar_raised))
                .when(made.is_lit(at), |row| row.bg(theme.hover))
                .child(named);
            made.option(at, row, is_open)
        });
        let mut parts = Vec::new();
        if !rows.is_empty() {
            parts.push(list.flex().flex_col().children(drawn));
        }
        if self.rows.goes_on() {
            parts.extend(self.goes_on(ladder, theme, cx));
        }
        parts
    }

    fn goes_on(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Secrets>,
    ) -> impl Iterator<Item = Stateful<Div>> + use<> {
        let refused = self.rows.refused().map(|refusal| {
            let said = words::unread(say!(more_secrets_did_not_read), &refusal.message);
            div()
                .id(SharedString::from(format!("{}-refused", self.more)))
                .text_color(theme.danger)
                .px(design::space::BLOCK)
                .child(said)
        });
        let reads = self.rows.is_reading_more();
        let reads = reads.then(|| design::spinner("reading", say!(reading_more_secrets), theme));
        let reads_more = self.reads_more;
        let more = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
            if let Some(mine) = &view.mine {
                mine.update(cx, reads_more);
            }
        });
        let more = design::pressed(design::row(self.more, ladder, theme), ladder)
            .role(Role::Button)
            .aria_label(say!(more_secrets))
            .aria_busy(reads.is_some())
            .focusable()
            .on_click(more)
            .child(design::row_title(say!(more_secrets), ladder, theme).text_color(theme.muted))
            .children(reads);
        refused.into_iter().chain([more])
    }
}

fn new_secret(view: &Secrets, ladder: &Ladder, theme: &Theme, cx: &mut Context<Secrets>) -> Div {
    let Some(Making { name, label }) = &view.form else {
        let start = cx.listener(|view: &mut Secrets, pressed: &ClickEvent, window, cx| {
            view.start_form(cx);
            if is_by_keys(pressed) {
                window.focus(NEW_NAME);
            }
        });
        return div().p(design::space::BLOCK).child(
            design::button(NEW, say!(new_secret), ladder, theme, start).kind(design::Kind::Outline),
        );
    };
    let make = cx.listener(|view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        view.make(is_by_keys(pressed), cx)
    });
    let submit = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.make(true, cx));
    let leave = cx.listener(|view: &mut Secrets, pressed: &ClickEvent, window, cx| {
        view.leave_form(cx);
        if is_by_keys(pressed) {
            window.focus(NEW);
        }
    });
    let busy = view.out.is_some();
    let make = design::button("secret-make", say!(make_secret), ladder, theme, make)
        .kind(design::Kind::Primary)
        .enabled(!name.text().trim().is_empty())
        .busy(busy);
    let leave = design::button("secret-new-cancel", say!(cancel), ladder, theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::BLOCK)
        .child(field(NEW_NAME, name, say!(name_like_github), ladder, theme))
        .child(
            field(
                "secret-new-label",
                label,
                say!(what_it_is_in_few),
                ladder,
                theme,
            )
            .on_submit(submit),
        )
        .child(verb(ladder).gap(design::space::XS).child(make).child(leave))
}

struct Shown<'a> {
    open: &'a OpenSecret,
    entity: &'a Entity<OpenSecret>,
    label: &'a str,
    from: Option<&'a str>,
    mine: &'a Mine,
    owned: &'a Entity<Mine>,
}

fn detail_pane(
    view: &Secrets,
    secret: &Shown,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let open = secret.open;
    let heading = (!alone).then(|| design::heading("secret-name", open.name.clone(), 1, theme));
    let danger = |said: String| div().text_color(theme.danger).child(said);
    let waiting = secret.mine.waits_for(&open.name);
    let wants_value = waiting.iter().any(|waiting| waiting.wants_value);
    let puts = open.kept().map_or(words::PUT_NEW.said(), Kept::puts);
    let puts = (!wants_value).then_some(puts);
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
        let retry = asks(secret.entity, OpenSecret::read_value);
        let unread = say!(where_its_value_stands_did);
        pane = pane.child(refused("secret-value", unread, refusal, retry, ladder, theme).px_0());
    }
    let untaken = open.value.ready().and_then(|value| value.untaken.as_ref());
    pane = pane
        .children(untaken.map(|why| danger(words::untaken(why))))
        .child(value_box(
            view, &open.name, &open.put, puts, ladder, theme, cx,
        ));
    let unread = secret.mine.waiting.failed();
    if unread.is_some() || !waiting.is_empty() {
        pane = pane.child(
            design::section_head("secret-waiting", say!(waiting_for_you), ladder, theme).px_0(),
        );
    }
    if let Some(refusal) = unread {
        let retry = asks(secret.owned, Mine::read_waiting);
        let unread = say!(what_waits_for_you_did);
        pane = pane.child(refused("secret-asks", unread, refusal, retry, ladder, theme).px_0());
    }
    for waiting in &waiting {
        let gets_it = waiting
            .asker
            .filter(|asker| waiting.wants_value && open.picked(*asker));
        pane = pane.child(match gets_it {
            Some(asker) => framed(theme).child(words::gets_it(&view.named(asker))),
            None => ask_card(view, waiting, None, ladder, theme, cx),
        });
    }
    pane.child(whom::readers(
        view,
        (secret.entity, open),
        ladder,
        theme,
        cx,
    ))
    .child(design::section_head("secret-here", say!(on_this_device), ladder, theme).px_0())
    .child(here_box(view, secret, ladder, theme, cx))
}

fn shared_pane(
    view: &Secrets,
    secret: &Shown,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let open = secret.open;
    let heading = (!alone).then(|| design::heading("secret-name", open.name.clone(), 1, theme));
    let face = view.accounts.faces().of(open.owner);
    let from = secret.from.map(words::from).unwrap_or_default();
    let from = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::face(face, ladder.avatar_inline, theme))
        .child(div().min_w_0().truncate().child(from));
    div()
        .id("shared-detail")
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .children(heading)
        .child(design::quiet(secret.label.to_owned(), theme))
        .child(from)
        .child(design::section_head("secret-here", say!(on_this_device), ladder, theme).px_0())
        .child(here_box(view, secret, ladder, theme, cx))
}

pub(crate) fn verb(ladder: &Ladder) -> Div {
    let row = div().flex();
    match ladder.touch {
        true => row.flex_col(),
        false => row,
    }
}

fn kept_badge(open: &OpenSecret, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let kept = open.kept()?;
    let (tone, soft) = match kept {
        Kept::Held => (theme.success, theme.success_soft),
        Kept::Taking | Kept::Nowhere => (theme.warning, theme.warning_soft),
    };
    Some(design::badge("secret-kept", kept.words(), ladder, tone, soft).self_start())
}

/// Where a value is typed, behind the button `opened_by` names; with none, the box always stands.
fn value_box(
    view: &Secrets,
    name: &str,
    put: &Entity<Put>,
    opened_by: Option<&'static str>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let held = put.get();
    if let Some(puts) = opened_by.filter(|_| !held.is_open) {
        let put = put.clone();
        let start = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
            put.update(cx, Put::start);
            if is_by_keys(pressed) {
                window.focus(VALUE);
            }
        });
        return verb(ladder).child(
            design::button(PUT_NEW, puts, ladder, theme, start).kind(design::Kind::Outline),
        );
    }
    let busy = view.out.is_some();
    let (named, typed) = (name.to_owned(), put.clone());
    let press = cx.listener(move |view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        let by_keys = is_by_keys(pressed);
        view.put(named.clone(), typed.clone(), by_keys, cx)
    });
    let (named, typed) = (name.to_owned(), put.clone());
    let submit = cx.listener(move |view: &mut Secrets, _: &(), _, cx| {
        view.put(named.clone(), typed.clone(), true, cx)
    });
    let row = div()
        .flex()
        .gap(design::space::XS)
        .child(
            field(VALUE, &held.typed, say!(paste_value), ladder, theme)
                .secure(true)
                .flex_1()
                .disabled(busy)
                .on_submit(submit),
        )
        .child(
            design::button("secret-put", say!(put_value), ladder, theme, press)
                .kind(design::Kind::Primary)
                .enabled(!held.typed.text().is_empty())
                .busy(busy),
        );
    if opened_by.is_none() {
        return row;
    }
    let put = put.clone();
    let cancel = cx.listener(move |_: &mut Secrets, pressed: &ClickEvent, window, cx| {
        put.update(cx, Put::close);
        if is_by_keys(pressed) {
            window.focus(PUT_NEW);
        }
    });
    row.child(
        design::button("secret-put-cancel", say!(cancel), ladder, theme, cancel)
            .kind(design::Kind::Quiet),
    )
}

fn framed(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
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
    let title = words::asks_here(&who, &waiting.name);
    let no_value = waiting.wants_value.then(|| {
        design::badge(
            SharedString::from(format!("ask-{}-no-value", waiting.id)),
            say!(no_value_in_vault),
            ladder,
            theme.warning,
            theme.warning_soft,
        )
        .self_start()
    });
    let put = put.filter(|_| waiting.wants_value);
    let approvals = view.approvals(waiting.request).map(|link| {
        let id = SharedString::from(format!("ask-{}-approvals", waiting.id));
        design::open_button(id, say!(open_approvals), link, ladder, theme)
    });
    framed(theme)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .children(no_value)
        .children(put.map(|put| value_box(view, &waiting.name, put, None, ladder, theme, cx)))
        .child(design::quiet(say!(approve_or_decline_it_in), theme))
        .children(approvals.map(|approvals| verb(ladder).child(approvals)))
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
        return match here.failed() {
            Some(refusal) => {
                let retry = asks(secret.owned, Mine::read_here);
                let unread = say!(what_this_device_asked_for);
                div().child(refused("secret-here", unread, refusal, retry, ladder, theme).px_0())
            }
            None => div().child(design::reading("secret-here-read", say!(reading), theme)),
        };
    };
    let busy = view.out.is_some();
    let mut of_it = asked.iter().filter(|asked| asked.is_of(secret.open));
    let Some(AskedHere { id, state, .. }) = of_it.next() else {
        if let Some(Kept::Nowhere) = secret.open.kept() {
            return div().child(design::quiet(say!(put_its_value_in_first), theme));
        }
        let (owner, name) = (secret.open.owner, secret.open.name.clone());
        let ask = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
            view.ask_here(owner, name.clone(), cx)
        });
        let kind = match secret.from {
            Some(_) => design::Kind::Primary,
            None => design::Kind::Outline,
        };
        return verb(ladder).child(
            design::button(
                "secret-ask-here",
                say!(get_it_on_this_device),
                ladder,
                theme,
                ask,
            )
            .kind(kind)
            .busy(busy),
        );
    };
    let id = *id;
    let open = secret.entity.clone();
    let done = cx
        .listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| view.done(id, open.clone(), cx));
    let done = design::button(
        SharedString::from(format!("here-{id}-done")),
        say!(done),
        ladder,
        theme,
        done,
    )
    .kind(match secret.from {
        Some(_) => design::Kind::Outline,
        None => design::Kind::Primary,
    })
    .busy(busy);
    let quiet = |said: String| design::quiet(said, theme);
    let column = div().flex().flex_col().gap(design::space::XS);
    match state {
        Here::WaitsForOwner => div().child(quiet(words::waits_for(secret.from))),
        Here::WaitsForValue => div().child(quiet(words::no_value_yet(secret.from))),
        Here::Approved => div().child(quiet(words::coming(secret.from).to_owned())),
        Here::Failed(why) => column
            .child(
                div()
                    .text_color(theme.danger)
                    .child(words::failed_here(why)),
            )
            .child(done),
        Here::Declined => column
            .child(design::quiet(say!(declined), theme))
            .child(done),
        Here::Answered(sealed) => column
            .children(delivered(secret, id, sealed, ladder, theme, cx))
            .child(quiet(words::only_here(secret.from)))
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
) -> [Stateful<Div>; 2] {
    let shown = (secret.open.shown.as_ref())
        .filter(|(shown, _)| *shown == id)
        .map(|(_, value)| value.clone());
    let is_shown = shown.is_some();
    let named = shown
        .clone()
        .unwrap_or_else(|| say!(value_not_shown).to_owned());
    let masked = shown.unwrap_or_else(|| "•••• •••• •••• ••••".to_owned());
    let value = div()
        .id("here-value")
        .role(Role::Group)
        .aria_label(named)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(design::mono(masked));
    let press = |copy: bool| -> Press {
        let (open, sealed) = (secret.entity.clone(), sealed.to_vec());
        Box::new(move |_, _, cx| {
            open.update(cx, |open, cx| open.show(id, sealed.clone(), copy, cx));
        })
    };
    let named = |verb: &str| SharedString::from(format!("here-{id}-{verb}"));
    let (says, shows): (_, Press) = match is_shown {
        true => (say!(hide), Box::new(asks(secret.entity, OpenSecret::hide))),
        false => (say!(show), press(false)),
    };
    let show = design::button(named("show"), says, ladder, theme, shows);
    let copied = secret.open.answers.of(COPY, cx);
    let copy = design::button(named(COPY), say!(copy), ladder, theme, press(true))
        .result(say!(copied), copied);
    let verbs_of = [show, copy].map(|verb| verb.kind(design::Kind::Outline));
    let verbs = div().id("here-verbs").flex().gap(design::space::XS);
    let verbs = verbs.children(verbs_of);
    [value, verbs]
}
