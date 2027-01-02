//! What the view draws: the list beside the secret that is open, or one of them at a time on a phone
//! and in a pane too narrow for both. It only reads.
use view::design::{self, Ladder, Presses, Stand};
use view::prelude::*;
use view::{AnyElement, Div, FontWeight, Paged, Rems, Stateful};

use crate::mine::Mine;
use crate::open::OpenSecret;
use crate::read::Listed;
use crate::value::{self, Shown};
use crate::{At, Route, Secrets, delete, whom, words};

const LIST: &str = "secrets-rows";
const SHARED: &str = "shared-rows";
pub(crate) const NEW: &str = "secret-new";
const NEW_NAME: &str = "secret-new-name";
const NEW_VALUE: &str = "secret-new-value";
const NEW_LABEL: &str = "secret-new-label";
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
        (Some(open), Some(_)) if alone => Some(open.get().name.clone()),
        _ => None,
    };
    let body = body(view, alone, ladder, &theme, cx);
    let mut said = view
        .refused_at(At::Elsewhere)
        .map(str::to_owned)
        .map(|said| {
            let line = div()
                .px(design::space::BLOCK)
                .py(design::space::XS)
                .text_color(theme.danger);
            let dismiss = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.dismiss_refused(cx));
            let (id, words) = ("secrets-refused", said.clone());
            design::goes_line(id, words, said, line, ladder, &theme, dismiss)
        });
    let is_over = page_of.is_some();
    let nowhere = view
        .visits
        .led_nowhere(|view| &mut view.visits, ladder, &theme, cx);
    let (over_the_page, over_both) = match alone {
        true => (nowhere, None),
        false => (None, nowhere),
    };
    let body = match alone {
        true => page_alone(view, page_of, ladder, &theme, cx)
            .over_content(over_the_page)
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
    let pops = is_over & view.visits.pops(view.route.depth());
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
        .text_type(design::text::BODY)
        .when(pops, |root| root.on_back(back))
        .children(said)
        .children(over_both)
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
    let (title, nav) = match page_of {
        Some(name) => (name, over_the_list),
        None => (say!(secrets).to_owned(), design::Nav::Child),
    };
    design::page("secrets-page", title, nav, ladder, theme)
}

impl Secrets {
    fn list_of_the_open_one(&self) -> &'static str {
        match &self.route {
            Route::Secret { owner, .. } if self.is_another(*owner) => SHARED,
            Route::Secret { .. } | Route::List => LIST,
        }
    }
}

pub(crate) fn refused(
    id: &str,
    what: &str,
    refusal: &Error,
    retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let why = words::unread(what, &design::sentence(refusal));
    design::refused(id, why, ladder, theme, retry)
}

pub(crate) fn why(id: &'static str, said: &str, theme: &Theme) -> Stateful<Div> {
    let line = div().id(id).min_w_0().text_color(theme.danger);
    line.child(said.to_owned())
}

/// Why what was asked for here was refused. It has room of its own, so it covers nothing, and stands
/// until the person asks again or leaves.
pub(crate) fn refused_here(view: &Secrets, at: At, theme: &Theme) -> Option<Stateful<Div>> {
    let said = view.refused_at(at)?;
    Some(why("secrets-refused", said, theme))
}

/// A refusal in line with the words over it, but for a finger's, whose ground needs its own room.
pub(crate) fn in_line(refused: Stateful<Div>, ladder: &Ladder) -> Stateful<Div> {
    match ladder.touch {
        true => refused,
        false => refused.px_0(),
    }
}

pub(crate) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub(crate) fn asks<T: 'static>(
    of: &Entity<T>,
    read: fn(&mut T, &mut Context<T>),
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<T> {
    let of = of.clone();
    move |_, _, cx| of.update(cx, read)
}

fn list_to_come(ladder: &Ladder, theme: &Theme) -> AnyElement {
    let list = design::coming("secrets-reading", say!(loading), ladder, theme);
    let list = list.rows(design::Lead::Icon, design::placeholder::PAGE);
    list.build().into_any_element()
}

fn secret_to_come(ladder: &Ladder, theme: &Theme) -> AnyElement {
    let secret = design::coming("secrets-reading", say!(loading), ladder, theme);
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
    let Some(owned) = &view.mine else {
        return match view.nobody() {
            Some(nobody) => {
                let yours = say!(your_secrets_in_text);
                let screen = nobody.screen("secrets-nobody", "lock", yours, ladder, theme, cx);
                screen.into_any_element()
            }
            None => list_to_come(ladder, theme),
        };
    };
    let mine = owned.get();
    if let Some(refusal) = mine.listed.failed() {
        let retry = asks(owned, Mine::read_listed);
        let unread = say!(could_not_load_your_secrets);
        return refused("secrets", unread, refusal, retry, ladder, theme).into_any_element();
    }
    if mine.listed.is_loading() {
        return list_to_come(ladder, theme);
    }
    let detail = match &view.open {
        Some(open) => opened(view, open, alone, ladder, theme, cx),
        None if alone => return list_pane(view, &mine, true, ladder, theme, cx).into_any_element(),
        None if mine.has_none() => empty(
            "secrets-none",
            say!(no_secrets_yet),
            say!(store_a_password_or_key),
            ladder,
            theme,
        ),
        None => empty(
            "secrets-pick",
            say!(select_a_secret),
            say!(see_its_value_and_who),
            ladder,
            theme,
        ),
    };
    match alone {
        true => detail,
        false => beside_the_list(view, &mine, detail, ladder, theme, cx),
    }
}

fn empty(id: &'static str, title: &str, hint: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::empty_state(id, "lock", title.to_owned(), hint.to_owned(), ladder, theme)
        .into_any_element()
}

fn opened(
    view: &Secrets,
    entity: &Entity<OpenSecret>,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> AnyElement {
    let open = entity.get();
    let from = view.owner_named(&open);
    if let Some(refusal) = open.row.failed() {
        let retry = asks(entity, OpenSecret::read_row);
        let unread = say!(could_not_load_this_secret);
        return refused("secret", unread, refusal, retry, ladder, theme).into_any_element();
    }
    let Some(row) = open.row.ready() else {
        return secret_to_come(ladder, theme);
    };
    let not_shared = |owner: &str| {
        let hint = words::not_shared_hint(owner);
        let title = words::not_shared(&open.name);
        empty("secret-not-shared", &title, &hint, ladder, theme)
    };
    let is_awaited = open.stands.ready().is_none() & open.stands.failed().is_none();
    match (row, from.as_deref()) {
        (None, None) => empty(
            "secret-gone",
            say!(secret_not_found),
            say!(it_may_have_been_removed),
            ladder,
            theme,
        ),
        (None, Some(owner)) => not_shared(owner),
        (Some(_), _) if is_awaited => secret_to_come(ladder, theme),
        (Some(_), Some(owner)) if open.may_read() == Some(false) => not_shared(owner),
        (Some(row), from) => {
            let secret = Shown {
                open: &open,
                entity,
                label: &row.label,
                from,
            };
            match from {
                None => detail_pane(view, &secret, alone, ladder, theme, cx).into_any_element(),
                Some(owner) => {
                    shared_pane(view, &secret, owner, alone, ladder, theme, cx).into_any_element()
                }
            }
        }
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

pub(crate) fn field(
    id: &'static str,
    text: &TextField,
    hint: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Input {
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
        list = list
            .child(design::quiet(say!(store_a_password_or_key), theme).px(design::space::BLOCK));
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
        let unread = say!(could_not_load_shared);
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
            let said = words::unread(say!(could_not_load_more), &design::sentence(refusal));
            div()
                .id(SharedString::from(format!("{}-refused", self.more)))
                .text_color(theme.danger)
                .px(design::space::BLOCK)
                .child(said)
        });
        let reads = self.rows.is_reading_more();
        let reads = reads.then(|| design::spinner("reading", say!(loading_more_secrets), theme));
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
    let Some(form) = &view.form else {
        let start = cx.listener(|view: &mut Secrets, _: &ClickEvent, window, cx| {
            view.start_form(cx);
            window.focus(NEW_NAME);
        });
        return div().p(design::space::BLOCK).child(
            design::button(NEW, say!(new_secret), ladder, theme, start).kind(design::Kind::Outline),
        );
    };
    let make = cx.listener(|view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        view.make(is_by_keys(pressed), cx)
    });
    let submits = || cx.listener(|view: &mut Secrets, _: &(), _, cx| view.make(true, cx));
    let leave = cx.listener(|view: &mut Secrets, pressed: &ClickEvent, window, cx| {
        view.leave_form(cx);
        if is_by_keys(pressed) {
            window.focus(NEW);
        }
    });
    let busy = view.out.is_some();
    let make = design::button("secret-make", say!(create), ladder, theme, make)
        .kind(design::Kind::Primary)
        .enabled(form.is_whole())
        .busy(busy);
    let leave = design::button("secret-new-cancel", say!(cancel), ladder, theme, leave)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    let fields = [
        field(NEW_NAME, &form.name, say!(name_like_github), ladder, theme),
        field(NEW_VALUE, &form.value, say!(paste_a_value), ladder, theme).secure(true),
        field(
            NEW_LABEL,
            &form.label,
            say!(description_optional),
            ladder,
            theme,
        ),
    ];
    let is_out = busy & form.is_sent;
    let fields = fields.map(|field| field.disabled(is_out).on_submit(submits()));
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::BLOCK)
        .children(fields)
        .children(refused_here(view, At::New, theme))
        .child(verb(ladder).gap(design::space::XS).child(make).child(leave))
}

fn detail_pane(
    view: &Secrets,
    secret: &Shown,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    pane("secret-detail", secret, alone, theme)
        .child(value::drawn(view, secret, ladder, theme, cx))
        .child(whom::readers(
            view,
            (secret.entity, secret.open),
            ladder,
            theme,
            cx,
        ))
        .children(delete::drawn(view, secret, ladder, theme, cx))
}

fn shared_pane(
    view: &Secrets,
    secret: &Shown,
    owner: &str,
    alone: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let face = view.accounts.faces().of(secret.open.owner);
    let from = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(design::face(face, ladder.avatar_inline, theme))
        .child(div().min_w_0().truncate().child(words::from(owner)));
    pane("shared-detail", secret, alone, theme)
        .child(from)
        .child(value::drawn(view, secret, ladder, theme, cx))
}

fn pane(id: &'static str, secret: &Shown, alone: bool, theme: &Theme) -> Stateful<Div> {
    let name = secret.open.name.clone();
    let heading = (!alone).then(|| design::heading("secret-name", name, 1, theme));
    let label = (!secret.label.is_empty()).then(|| design::quiet(secret.label.to_owned(), theme));
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .children(heading)
        .children(label)
}

pub(crate) fn verb(ladder: &Ladder) -> Div {
    let row = div().flex();
    match ladder.touch {
        true => row.flex_col(),
        false => row,
    }
}

pub(crate) fn framed(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
}

/// A question in place: what a press does, said before it, with the way back.
pub(crate) struct Question {
    pub(crate) id: &'static str,
    pub(crate) asked: String,
    pub(crate) said: String,
    pub(crate) refused: Option<Stateful<Div>>,
}

impl Question {
    pub(crate) fn drawn(
        self,
        act: impl IntoElement,
        leave: impl IntoElement,
        ladder: &Ladder,
        theme: &Theme,
    ) -> Stateful<Div> {
        let Question {
            id,
            asked,
            said,
            refused,
        } = self;
        framed(theme)
            .id(id)
            .role(Role::Group)
            .aria_label(design::heard([asked.clone(), said.clone()]))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(asked))
            .child(said)
            .children(refused)
            .child(verb(ladder).gap(design::space::XS).child(act).child(leave))
    }
}
