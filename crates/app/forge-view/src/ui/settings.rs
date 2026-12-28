//! Repository settings: the default head, the force/delete flags and who
//! may write, as setting rows. Nothing the contract does not expose
//! appears here.
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::select::Writer;
use crate::state::Menu;
use crate::ui::changes::people_picker;
use crate::ui::components::{button, dropdown, id, ref_label, writers_refused};
use crate::ui::{PAGE_X, pending, reading, scroller, staged};
use crate::words;
use crate::{Forge, Stage};
use forge_contract::{Reply, Settings};
use view::design::Ladder;
use view::faces::Wearer;

const ROWS_W: Pixels = px(664.);
const GRANT_W: Pixels = px(220.);

pub(crate) fn render(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let column = scroller("forge-settings")
        .px(PAGE_X + design::space::SM)
        .py(design::space::LG)
        .gap_0()
        .children(pending(forge, &forge.settings_scope(), cx, theme, ladder));
    let reply = match staged(
        forge,
        &forge.repo_query(),
        "forge-settings-repo",
        words::READING_REPOSITORY,
        cx,
        theme,
        ladder,
    ) {
        Ok(reply) => reply,
        Err(state) => return column.child(state).into_any_element(),
    };
    let Reply::Repo { repo, .. } = reply else {
        return column.into_any_element();
    };
    let asked = forge.settings_asked(&repo.repo.settings);
    let save = cx.listener(|forge, _: &ClickEvent, _, cx| forge.configure(cx));
    let rows = div()
        .id(id("forge-settings-rows"))
        .max_w(ROWS_W)
        .flex()
        .flex_col()
        .child(group("forge-settings-title", say!(refs), theme))
        .child(design::setting_row(
            id("forge-settings-heads"),
            say!(default_head),
            say!(what_clone_checks_out_and),
            heads(forge, &asked, cx, theme),
            ladder,
            theme,
        ))
        .children(flags(forge, &asked, cx, theme, ladder))
        .children((!forge.only_reads()).then(|| {
            div().flex().justify_end().py(design::space::LG).child(
                button(id("forge-settings-save"), say!(save), ladder, theme, save)
                    .kind(design::Kind::Primary)
                    .enabled(forge.may_configure()),
            )
        }))
        .child(group("forge-settings-access-title", say!(access), theme))
        .children(crate::policies::repo_row(forge, ladder, theme))
        .children(crate::policies::settings_row(forge, ladder, theme))
        .child(access_row(
            "owner",
            forge.principal_name(&repo.repo.owner),
            forge.faces().by(&repo.repo.owner),
            say!(owner),
            None,
            theme,
        ))
        .children(writers(forge, cx, theme, ladder))
        .children((!forge.only_reads()).then(|| grant_field(forge, cx, theme, ladder)));
    column.child(rows).into_any_element()
}

fn group(key: &str, title: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id(key.to_owned()))
        .pt(design::space::LG)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .text_size(design::text::SECONDARY)
        .font_weight(FontWeight::SEMIBOLD)
        .role(Role::Heading)
        .aria_level(2)
        .child(title.to_owned())
}

fn heads(forge: &Forge, asked: &Settings, cx: &mut Context<Forge>, theme: &Theme) -> AnyElement {
    if forge.only_reads() {
        let head = div().id(id("forge-settings-head-read"));
        return head.child(ref_label(&asked.head)).into_any_element();
    }
    let picks = (Menu::Head, say!(default_head));
    dropdown(picks, ref_label(&asked.head), forge, cx, theme)
}

fn flags(
    forge: &Forge,
    asked: &Settings,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> [Stateful<Div>; 2] {
    let force = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.change_settings(|asked| asked.allow_force = !asked.allow_force, cx);
    });
    let delete = cx.listener(|forge, _: &ClickEvent, _, cx| {
        forge.change_settings(|asked| asked.allow_delete = !asked.allow_delete, cx);
    });
    let configures = forge.may_configure();
    [
        design::setting_row(
            id("forge-settings-force-row"),
            say!(allow_force_pushes),
            say!(let_writers_rewrite_branchs_history),
            design::switch(
                id("forge-settings-force"),
                say!(allow_force_pushes),
                asked.allow_force,
                configures,
                ladder,
                theme,
                force,
            ),
            ladder,
            theme,
        ),
        design::setting_row(
            id("forge-settings-delete-row"),
            say!(allow_ref_deletion),
            say!(let_writers_delete_branches_and),
            design::switch(
                id("forge-settings-delete"),
                say!(allow_ref_deletion),
                asked.allow_delete,
                configures,
                ladder,
                theme,
                delete,
            ),
            ladder,
            theme,
        ),
    ]
}

fn access_row(
    key: &str,
    name: String,
    wearer: Wearer,
    role: &str,
    action: Option<AnyElement>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id(format!("forge-writer-{key}")))
        .flex()
        .items_center()
        .gap(design::space::LG)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            design::face(wearer, design::size::AVATAR, theme)
                .border_1()
                .border_color(theme.border)
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(
                    div()
                        .text_size(design::text::SECONDARY)
                        .text_color(theme.muted)
                        .child(role.to_owned()),
                ),
        )
        .children(action)
}

fn grant_field(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let grant = cx.listener(|forge, _: &ClickEvent, _, cx| forge.grant(cx));
    let form = forge.settings_form();
    let matches = match form.is_some_and(|form| form.sought().is_some()) {
        true => {
            let fill =
                |forge: &mut Forge, person: forge_contract::Principal, window: &mut Window| {
                    if let Some(number) = person.account() {
                        let form = forge.settings_form_mut();
                        form.grant.reset(number.to_string());
                        window.focus(id("forge-settings-grant"));
                    }
                };
            let named = ("forge-grant-pick", say!(members));
            Some(people_picker(forge, named, &[], fill, cx, theme, ladder))
        }
        false => None,
    };
    let control = div()
        .flex()
        .gap(design::space::SM)
        .items_center()
        .children(form.map(|form| {
            design::field_box(
                Input::new(
                    id("forge-settings-grant-input"),
                    &form.grant,
                    say!(grant_write_access),
                ),
                &design::POINTER,
                theme,
            )
            .w(GRANT_W)
            .placeholder(say!(search_members))
            .when(forge.may_grant(), |input| {
                input.on_submit(cx.listener(|forge, _: &(), _, cx| forge.grant(cx)))
            })
        }))
        .child(
            button(
                id("forge-settings-grant"),
                say!(grant),
                ladder,
                theme,
                grant,
            )
            .kind(design::Kind::Outline)
            .enabled(forge.may_grant()),
        );
    div()
        .id(id("forge-settings-access"))
        .flex()
        .flex_col()
        .child(design::setting_row(
            id("forge-settings-grant-row"),
            say!(grant_write_access),
            say!(pick_member_they_can_push),
            control,
            ladder,
            theme,
        ))
        .when_some(matches, |access, (list, people)| {
            access.child(
                list.flex()
                    .flex_wrap()
                    .gap(design::space::XXS)
                    .py(design::space::SM)
                    .children(people),
            )
        })
}

fn writers(
    forge: &Forge,
    cx: &mut Context<Forge>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    match forge.writers_stage() {
        Stage::Ready(list) => writer_rows(forge, &Writer::rows(list), cx, theme)
            .into_iter()
            .map(IntoElement::into_any_element)
            .collect(),
        Stage::Loading => vec![reading(
            "forge-settings-writers",
            words::READING_WRITERS,
            theme,
            ladder,
        )],
        Stage::Failed(refusal) => {
            let refused = writers_refused("forge-settings-writers", refusal, cx, (ladder, theme));
            vec![refused.m(design::space::SM).into_any_element()]
        }
    }
}

fn writer_rows(
    forge: &Forge,
    writers: &[Writer],
    cx: &mut Context<Forge>,
    theme: &Theme,
) -> Vec<Stateful<Div>> {
    writers
        .iter()
        .map(|key| {
            let revoke = cx.listener({
                let key = key.clone();
                move |forge, _: &ClickEvent, _, cx| forge.revoke(key.clone(), cx)
            });
            let owns = forge.may_grant();
            let danger = theme.danger;
            let action = div()
                .id(id(format!("forge-settings-revoke-{}", key.key())))
                .px(design::space::SM)
                .py(design::space::XXS)
                .text_size(design::text::SECONDARY)
                .text_color(if owns { danger } else { theme.muted })
                .role(Role::Button)
                .aria_label(words::revoke(&forge.writer_name(key)))
                .when(!owns, |action| action.aria_disabled(true))
                .when(owns, |action| {
                    action
                        .hover(|style| style.text_decoration_1())
                        .focusable()
                        .on_click(revoke)
                })
                .child(say!(revoke));
            access_row(
                &key.key(),
                forge.writer_name(key),
                forge.writer_face(key),
                say!(can_write),
                (!forge.only_reads()).then(|| action.into_any_element()),
                theme,
            )
        })
        .collect()
}
