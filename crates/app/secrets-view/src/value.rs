//! The value of the open secret on this device: hidden until a press, or why it doesn't open here and
//! what brings it; on its owner's page also the box a new one is typed in, and one quiet line where
//! the value is worth rotating.
use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::open::{COPY, Here, OpenSecret, PUT_NEW, Put};
use crate::ui::{Press, asks, field, framed, in_line, is_by_keys, refused, refused_here, why};
use crate::{At, Secrets, words};

pub(crate) const TYPED: &str = "secret-value";
const HIDDEN: &str = "•••• •••• •••• ••••";

/// The open secret, and whom it is from where that is somebody else.
#[derive(Clone, Copy)]
pub(crate) struct Shown<'a> {
    pub(crate) open: &'a OpenSecret,
    pub(crate) entity: &'a Entity<OpenSecret>,
    pub(crate) label: &'a str,
    pub(crate) from: Option<&'a str>,
}

/// That the value is worth rotating, and why; none where nothing says so.
fn to_rotate(view: &Secrets, open: &OpenSecret, theme: &Theme) -> Option<Stateful<Div>> {
    let stands = open.stands.ready()?.as_ref()?;
    let said = words::to_rotate(&stands.to_change(), |account| view.named(account))?;
    let line = design::quiet(said, theme).min_w_0();
    Some(line.id("secret-to-rotate"))
}

fn card(id: &'static str, title: &str, said: Vec<String>, theme: &Theme) -> Stateful<Div> {
    let heard = std::iter::once(title.to_owned()).chain(said.iter().cloned());
    framed(theme)
        .id(id)
        .role(Role::Group)
        .aria_label(design::heard(heard))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
        )
        .children(said.into_iter().map(|said| div().child(said)))
}

/// What stands where the value would, in words.
pub(crate) fn here_said(here: &Here, from: Option<&str>) -> Option<String> {
    Some(match here {
        Here::Reading => return None,
        Here::NoValue => words::no_value(from),
        Here::OnItsWay => say!(moving_to_your_devices).to_owned(),
        Here::NoCopy => words::no_copy(from),
        Here::Elsewhere | Here::Taken => say!(this_device_cant_open_it).to_owned(),
        Here::OldApp => say!(update_the_app).to_owned(),
        Here::Refused(why) => words::unread(say!(this_device_cant_open_it), why),
        Here::Opens => say!(value_is_ready).to_owned(),
    })
}

pub(crate) fn drawn(
    view: &Secrets,
    secret: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let column = div().flex().flex_col().gap(design::space::SM);
    let reading = || design::reading("secret-here-read", say!(loading), theme);
    let Some(here) = secret.open.here(&view.entering) else {
        return match secret.open.stands.failed() {
            Some(refusal) => {
                let retry = asks(secret.entity, OpenSecret::read_stands);
                let unread = say!(could_not_load_value);
                let refused = refused("value", unread, refusal, retry, ladder, theme);
                column.child(in_line(refused, ladder))
            }
            None => column.child(reading()),
        };
    };
    let said = here_said(&here, secret.from).unwrap_or_default();
    let opens = here == Here::Opens;
    let enters = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.enter(true, cx));
    let column = match here {
        Here::Reading => column.child(reading()),
        Here::NoValue | Here::OnItsWay | Here::NoCopy | Here::OldApp => {
            column.child(div().id("here-said").child(design::quiet(said, theme)))
        }
        Here::Elsewhere => {
            let ways = words::elsewhere(secret.from).into();
            column.child(card("here-elsewhere", &said, ways, theme))
        }
        Here::Taken => {
            let why = say!(another_device_has_the_same_key).to_owned();
            let opens = design::button("here-open", say!(open_it_here), ladder, theme, enters);
            let opens = opens.kind(design::Kind::Outline).busy(view.is_opening);
            let row = div().flex().child(opens);
            column.child(card("here-taken", &said, vec![why], theme).child(row))
        }
        Here::Refused(_) => {
            let refused = match view.is_opening {
                true => design::refused_again("here", said, ladder, theme),
                false => design::refused("here", said, ladder, theme, enters),
            };
            column.child(in_line(refused, ladder))
        }
        Here::Opens => column.child(value(secret.open, theme)),
    };
    let verbs = opens.then(|| verbs(secret, ladder, theme, cx));
    let unopened = secret.open.unopened.as_deref();
    let unopened = unopened.map(|said| why("here-unopened", said, theme));
    if secret.from.is_some() {
        return column.children(verbs).children(unopened);
    }
    let to_rotate = to_rotate(view, secret.open, theme);
    if secret.open.put.get().is_open {
        let typed = value_box(view, secret.open, ladder, theme, cx);
        let column = column.children(verbs).children(unopened).child(typed);
        let refused = refused_here(view, At::Value, theme);
        return column.children(refused).children(to_rotate);
    }
    let puts = starts_to_put(secret.open, ladder, theme, cx);
    let row = div().flex().flex_wrap().items_center();
    let row = row.gap(design::space::XS).children(verbs).child(puts);
    column.child(row.children(to_rotate)).children(unopened)
}

fn value(open: &OpenSecret, theme: &Theme) -> Stateful<Div> {
    let shown = open.shown.as_ref().map(|value| value.text.clone());
    let named = shown.clone();
    let named = named.unwrap_or_else(|| say!(value_hidden).to_owned());
    let drawn = shown.unwrap_or_else(|| HIDDEN.to_owned());
    div()
        .id("here-value")
        .role(Role::Group)
        .aria_label(named)
        .p(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(design::mono(drawn).whitespace_normal())
}

fn verbs(
    secret: &Shown,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Stateful<Div> {
    let opens = |copy: bool| -> Press {
        let open = secret.entity.clone();
        Box::new(
            cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                view.show(&open, copy, cx);
            }),
        )
    };
    let copies = opens(true);
    let (says, shows): (_, Press) = match secret.open.shown {
        Some(_) => (say!(hide), Box::new(asks(secret.entity, OpenSecret::hide))),
        None => (say!(show), opens(false)),
    };
    let show = design::button("here-show", says, ladder, theme, shows);
    let copied = secret.open.answers.of(COPY, cx);
    let copy =
        design::button("here-copy", say!(copy), ladder, theme, copies).result(say!(copied), copied);
    let verbs = [show, copy].map(|verb| verb.kind(design::Kind::Outline));
    let row = div().id("here-verbs").flex().gap(design::space::XS);
    row.children(verbs)
}

fn starts_to_put(
    open: &OpenSecret,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> impl IntoElement + use<> {
    let put = open.put.clone();
    let start = cx.listener(move |_: &mut Secrets, _: &ClickEvent, window, cx| {
        put.update(cx, Put::start);
        window.focus(TYPED);
    });
    let stands = open.stands.ready().and_then(Option::as_ref);
    let puts = match stands.is_some_and(|stands| stands.value.is_some()) {
        true => words::PUT_NEW.said(),
        false => say!(add_value),
    };
    design::button(PUT_NEW, puts, ladder, theme, start).kind(design::Kind::Outline)
}

fn value_box(
    view: &Secrets,
    open: &OpenSecret,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Secrets>,
) -> Div {
    let (name, put) = (&open.name, &open.put);
    let held = put.get();
    let busy = view.out.is_some();
    let (named, typed) = (name.clone(), put.clone());
    let press = cx.listener(move |view: &mut Secrets, pressed: &ClickEvent, _, cx| {
        let by_keys = is_by_keys(pressed);
        view.put(named.clone(), typed.clone(), by_keys, cx)
    });
    let (named, typed) = (name.clone(), put.clone());
    let submit = cx.listener(move |view: &mut Secrets, _: &(), _, cx| {
        view.put(named.clone(), typed.clone(), true, cx)
    });
    let left = put.clone();
    let cancel = cx.listener(
        move |view: &mut Secrets, pressed: &ClickEvent, window, cx| {
            left.update(cx, Put::close);
            view.leaves(At::Value, cx);
            if is_by_keys(pressed) {
                window.focus(PUT_NEW);
            }
        },
    );
    let typed = field(TYPED, &held.typed, say!(paste_a_value), ladder, theme);
    let puts = design::button("secret-put", say!(save), ladder, theme, press)
        .kind(design::Kind::Primary)
        .enabled(!held.typed.text().is_empty())
        .busy(busy);
    let leaves = design::button("secret-put-cancel", say!(cancel), ladder, theme, cancel)
        .kind(design::Kind::Quiet)
        .enabled(!busy);
    let typed = typed.secure(true).flex_1().disabled(busy).on_submit(submit);
    let row = div().flex().gap(design::space::XS);
    row.child(typed).child(puts).child(leaves)
}
