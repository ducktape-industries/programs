//! The seated key, its account or the form that gives it one.
use super::*;
use crate::ui::photo::Presses;
use view::design::Ladder;
use view::faces::Wearer;

pub(super) fn account(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match &*view.account {
        Loadable::Ready(Some(Seat::Bare(key))) | Loadable::Reloading(Some(Seat::Bare(key)), _) => {
            column("settings/account/data")
                .gap_0()
                .child(who(
                    say!(unregistered_key),
                    say!(no_account_yet),
                    Wearer::unknown(),
                    None,
                    ladder,
                    theme,
                ))
                .child(group("settings/keys", say!(keys), Some(1), theme))
                .child(super::keys::row(
                    view,
                    say!(host_key).into(),
                    key,
                    super::keys::Stands::Alone,
                    cx,
                    ladder,
                    theme,
                ))
                .child(create_account(view, cx, theme, ladder))
                .into_any_element()
        }
        Loadable::Ready(Some(Seat::Stopped(stopped)))
        | Loadable::Reloading(Some(Seat::Stopped(stopped)), _) => {
            let wearer = view.accounts.faces().of(stopped.number);
            column("settings/account/data")
                .gap_0()
                .child(who(
                    &stopped.name,
                    say!(key_of_agent),
                    wearer,
                    None,
                    ladder,
                    theme,
                ))
                .child(group("settings/keys", say!(keys), Some(1), theme))
                .child(super::keys::row(
                    view,
                    say!(host_key).into(),
                    &stopped.key,
                    super::keys::Stands::Alone,
                    cx,
                    ladder,
                    theme,
                ))
                .child(
                    secondary("settings/account/note", &stopped.note, theme).pt(design::space::MD),
                )
                .into_any_element()
        }
        Loadable::Ready(Some(Seat::Account(account)))
        | Loadable::Reloading(Some(Seat::Account(account)), _) => {
            let about = words::about(account.number, &account.kind);
            let keys = super::keys::rows(view, &account.keys, cx, ladder, theme);
            let wearer = view.accounts.faces().of(account.number);
            let has_picture = account.avatar.is_some();
            let presses =
                super::photo::presses(view, account.number, has_picture, cx, ladder, theme);
            column("settings/account/data")
                .gap_0()
                .child(who(
                    &account.name,
                    &about,
                    wearer,
                    Some(presses),
                    ladder,
                    theme,
                ))
                .child(keys_head(view, account.keys.len(), theme))
                .children(keys)
                .children(add_device_help(view, theme))
                .children(super::trust::sections(view, account, cx, ladder, theme))
                .into_any_element()
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
            "settings/account/empty",
            "user-round",
            say!(no_account),
            say!(reading_takes_no_account),
            ladder,
            theme,
        )
        .p_0()
        .into_any_element(),
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.read_account(cx));
            design::refused(
                "settings/account",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element()
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "settings/account/loading";
            let account = design::coming(id, words::READING, ladder, theme).inset();
            let account = account.head(design::Lead::Face);
            let account = account.rows(design::Lead::Icon, design::placeholder::ROWS);
            account.build().into_any_element()
        }
    }
}

fn keys_head(view: &Settings, count: usize, theme: &Theme) -> Stateful<Div> {
    let ladder = &design::POINTER;
    let heading = design::room(div(), shared::WORDS)
        .id("settings/keys")
        .flex()
        .items_baseline()
        .gap(design::space::SM)
        .role(Role::Heading)
        .aria_level(2)
        .child(design::row_title(say!(keys), ladder, theme))
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(count.to_string()),
        );
    let add = (view.shows_add_device == Some(true)).then(|| {
        let open = |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            cx.host()
                .notify::<view::methods::HostShow>(view::methods::Place::AddDevice)
        };
        design::button(
            "settings/keys/add-device",
            say!(add_device),
            &design::POINTER,
            theme,
            open,
        )
    });
    div()
        .id("settings/keys/head")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .pt(design::space::XL)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .child(heading)
        .children(add)
}

fn add_device_help(view: &Settings, theme: &Theme) -> Option<Stateful<Div>> {
    let help = secondary(
        "settings/keys/help",
        say!(add_device_from_account_menu),
        theme,
    );
    (view.shows_add_device == Some(false)).then(|| help.pt(design::space::MD))
}

pub(super) fn who(
    name: &str,
    about: &str,
    wearer: Wearer,
    presses: Option<Presses>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (buttons, refused) = presses.map_or((None, None), |presses| {
        (Some(presses.buttons), presses.refused)
    });
    div()
        .id("settings/who")
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::LG)
        .pb(design::space::LG)
        .border_b_1()
        .border_color(theme.border)
        .child(
            design::face(wearer, design::size::AVATAR_LG, theme)
                .border_1()
                .border_color(theme.border),
        )
        .child(
            design::room(div(), shared::WORDS)
                .flex()
                .flex_col()
                .gap(design::space::HAIR)
                .child(
                    div()
                        .id("settings/who/name")
                        .text_type(ladder.body)
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.to_owned()),
                )
                .child(design::row_caption(about.to_owned(), ladder, theme)),
        )
        .children(buttons)
        .children(refused.map(|refused| refused.w_full()))
}

fn create_account(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let form = &view.create_account;
    let pressed =
        cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_create_account(cx));
    let mut name = field(
        "settings/account/create/name",
        words::CREATE_ACCOUNT.prompt.said(),
        say!(account_name),
        form,
        theme,
    );
    if !form.busy() {
        name = name
            .on_submit(cx.listener(|v: &mut Settings, _: &(), _, cx| v.submit_create_account(cx)));
    }
    let control = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(name)
        .child(submit(
            "settings/account/create/submit",
            words::CREATE_ACCOUNT.verb.said(),
            words::CREATE_ACCOUNT.busy.said(),
            form.busy(),
            design::Kind::Primary,
            theme,
            pressed,
        ));
    column("settings/account/create")
        .gap_0()
        .child(design::setting_row(
            "settings/account/create/row",
            say!(create_an_account),
            say!(your_key_isnt_linked_to),
            control,
            ladder,
            theme,
        ))
        .children(problem(
            "account/create",
            form,
            words::CREATE_ACCOUNT.empty.said(),
            theme,
        ))
        .into_any_element()
}
