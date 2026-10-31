//! What the view draws: the list of your secrets and the ones shared with you, the opened
//! secret's page, and the sheets that add, rotate and share one.
use view::design::{self, Column, Kind};
use view::prelude::*;
use view::wire::TextChange;

use crate::actions::GENERATED_LENGTH;
use crate::{Permission, Secret, Secrets, Sheet};

const NUMBER: Column = Column::Fixed(design::widths::NUMBER);

fn caption_of(secret: &Secret, owned: bool) -> String {
    let kind = if secret.key { "key" } else { "value" };
    match owned {
        true => format!("{kind} · {}", secret.name),
        false => format!(
            "from account {} · may {}",
            secret.owner,
            secret.may.join(", ")
        ),
    }
}

impl Secrets {
    fn list_rows(
        &self,
        secrets: &[Secret],
        owned: bool,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        secrets
            .iter()
            .map(|secret| {
                let (owner, name) = (secret.owner, secret.name.clone());
                let picked = (self.opened.as_ref())
                    .is_some_and(|opened| opened.owner == owner && opened.name == name);
                let open = cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                    view.open(owner, name.clone(), cx)
                });
                design::row(format!("secret-{}", secret.id()), ladder, theme)
                    .min_h(ladder.row_tall)
                    .when(picked, |row| row.bg(theme.surface_raised))
                    .role(Role::Button)
                    .focusable()
                    .on_click(open)
                    .child(
                        design::row_words(design::row_title(secret.label.clone(), ladder, theme))
                            .child(design::row_caption(
                                caption_of(secret, owned),
                                ladder,
                                theme,
                            )),
                    )
                    .child(design::chevron(ladder, theme))
                    .into_any_element()
            })
            .collect()
    }

    fn listed(&self, ladder: &design::Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let query = self.query.text().to_owned();
        let mine = match &*self.mine {
            Loadable::Idle | Loadable::Loading(_) => {
                design::quiet("Reading…", theme).into_any_element()
            }
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("mine", design::sentence(refusal), ladder, theme, retry)
                    .into_any_element()
            }
            Loadable::Ready(mine) | Loadable::Reloading(mine, _) if mine.is_empty() => {
                design::empty_state(
                    "no-secrets",
                    "key-round",
                    "No secrets yet",
                    "Add a password, a token or a key.",
                    ladder,
                    theme,
                )
                .into_any_element()
            }
            Loadable::Ready(mine) | Loadable::Reloading(mine, _) => {
                let found: Vec<Secret> = (mine.iter())
                    .filter(|secret| secret.found(&query))
                    .cloned()
                    .collect();
                match found.is_empty() {
                    true => div()
                        .px(design::space::BLOCK)
                        .py(design::space::MD)
                        .child(design::quiet("None of yours matches.", theme))
                        .into_any_element(),
                    false => div()
                        .flex()
                        .flex_col()
                        .children(self.list_rows(&found, true, ladder, theme, cx))
                        .into_any_element(),
                }
            }
        };
        let shared: Vec<Secret> = (self.shared.ready().cloned().unwrap_or_default())
            .into_iter()
            .filter(|secret| secret.found(&query))
            .collect();
        let search = Input::new("search", &self.query, "Search secrets")
            .placeholder("Label, name or owner")
            .on_change(cx.listener(|_: &mut Secrets, _: &TextChange, _, cx| cx.notify()));
        let add =
            cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.show(Sheet::Add, cx));
        div()
            .id("list")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                design::section(theme)
                    .child(design::section_bar(
                        design::heading("secrets-title", "Secrets", 1, theme)
                            .text_type(ladder.title),
                        design::button("add", "Add", ladder, theme, add).kind(Kind::Primary),
                    ))
                    .child(design::field(search, ladder, theme).lead("search")),
            )
            .child(design::section_head("yours", "Yours", ladder, theme))
            .child(mine)
            .when(!shared.is_empty(), |list| {
                list.child(
                    design::section_head("shared", "Shared with you", ladder, theme)
                        .child(shared.len().to_string()),
                )
                .children(self.list_rows(&shared, false, ladder, theme, cx))
            })
            .into_any_element()
    }

    fn page(
        &self,
        secret: Option<Secret>,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(opened) = &self.opened else {
            return div().into_any_element();
        };
        let owned = self.owned(opened.owner);
        let busy = self.busy.is_some();
        let label = secret
            .as_ref()
            .map(|secret| secret.label.clone())
            .unwrap_or_else(|| opened.name.clone());
        let is_key = secret.as_ref().is_some_and(|secret| secret.key);
        let may_read = owned
            || secret
                .as_ref()
                .is_some_and(|secret| secret.may.iter().any(|may| may == "read"));
        let back = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.close(cx));
        let reveal = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.reveal(cx));
        let copy = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.copy(cx));
        let rotate =
            cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.show(Sheet::Rotate, cx));
        let share =
            cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.show(Sheet::Share, cx));
        let remove = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.remove(cx));
        let shown = match &opened.revealed {
            Some(value) => value.clone(),
            None => "••••••••••••".into(),
        };
        let verbs = div()
            .flex()
            .flex_wrap()
            .gap(design::space::SM)
            .when(may_read && !is_key, |verbs| {
                verbs
                    .child(
                        design::button(
                            "reveal",
                            if opened.revealed.is_some() {
                                "Hide"
                            } else {
                                "Reveal"
                            },
                            ladder,
                            theme,
                            reveal,
                        )
                        .kind(Kind::Outline)
                        .busy(busy),
                    )
                    .child(
                        design::button("copy", "Copy", ladder, theme, copy)
                            .kind(Kind::Outline)
                            .busy(busy),
                    )
            })
            .when(owned, |verbs| {
                verbs
                    .child(
                        design::button("rotate", "Rotate", ladder, theme, rotate)
                            .kind(Kind::Outline),
                    )
                    .child(
                        design::button("share", "Share", ladder, theme, share).kind(Kind::Outline),
                    )
                    .child(
                        design::button("remove", "Remove", ladder, theme, remove)
                            .kind(Kind::Quiet)
                            .busy(busy),
                    )
            });
        let versions = opened.versions.iter().map(|version| {
            design::table_row(format!("version-{}", version.version), ladder, theme)
                .child(design::cell(
                    NUMBER,
                    design::mono(version.version.to_string()),
                ))
                .child(design::cell(Column::Share(1.), version.created.clone()))
        });
        let used = opened.used.iter().enumerate().map(|(at, used)| {
            design::table_row(format!("used-{}-{at}", used.time), ladder, theme)
                .child(design::cell(NUMBER, design::mono(used.account.to_string())))
                .child(design::cell(Column::Share(2.), used.route.clone()))
                .child(design::cell(Column::Share(1.), used.outcome.clone()))
        });
        let title = div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .min_w_0()
            .child(
                design::button("back", "Back", ladder, theme, back)
                    .kind(Kind::Quiet)
                    .small(),
            )
            .child(design::heading("page-title", label, 1, theme).text_type(ladder.title));
        let facts = (secret.as_ref()).map(|secret| SharedString::from(caption_of(secret, owned)));
        let value = design::section(theme)
            .when(!is_key, |value| {
                value.child(design::fact("Value", design::mono(shown), ladder, theme))
            })
            .child(verbs)
            .children((opened.failed.clone()).map(|why| div().text_color(theme.danger).child(why)));
        let versions = design::section(theme)
            .child(design::section_bar(
                design::row_title("Versions", ladder, theme),
                design::quiet(opened.versions.len().to_string(), theme),
            ))
            .child(
                design::table_head(ladder, theme)
                    .child(design::cell(NUMBER, "Version"))
                    .child(design::cell(Column::Share(1.), "Made")),
            )
            .children(versions);
        div()
            .id("page")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(
                design::section(theme)
                    .child(design::status_line(title, None, facts, None, ladder, theme)),
            )
            .child(value)
            .child(versions)
            .when(owned, |page| {
                page.child(
                    design::section(theme)
                        .child(design::row_title("Used by", ladder, theme))
                        .child(
                            design::table_head(ladder, theme)
                                .child(design::cell(NUMBER, "Account"))
                                .child(design::cell(Column::Share(2.), "Route"))
                                .child(design::cell(Column::Share(1.), "Outcome")),
                        )
                        .children(used),
                )
            })
            .into_any_element()
    }

    fn sheet(
        &self,
        sheet: Sheet,
        ladder: &design::Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.busy.is_some();
        let dismiss = cx.listener(|view: &mut Secrets, _: &(), _, cx| view.dismiss(cx));
        let cancel = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.dismiss(cx));
        let generate = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.generate(cx));
        let value = design::field(Input::new("value", &self.value, "Value"), ladder, theme)
            .label("Value")
            .caption(format!("Or generate {GENERATED_LENGTH} random characters."))
            .mono();
        let generator = design::button("generate", "Generate", ladder, theme, generate)
            .kind(Kind::Outline)
            .busy(busy);
        let (title, body, verb) = match sheet {
            Sheet::Add => {
                let add = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.add(cx));
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(design::space::LG)
                    .child(
                        design::field(Input::new("name", &self.name, "Name"), ladder, theme)
                            .label("Name")
                            .caption("How runs and views ask for it.")
                            .mono(),
                    )
                    .child(
                        design::field(Input::new("label", &self.label, "Label"), ladder, theme)
                            .label("Label"),
                    )
                    .child(value)
                    .child(generator);
                (
                    "Add a secret",
                    body,
                    design::button("add-secret", "Add", ladder, theme, add)
                        .kind(Kind::Primary)
                        .busy(busy)
                        .into_any_element(),
                )
            }
            Sheet::Rotate => {
                let rotate =
                    cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.rotate(cx));
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(design::space::LG)
                    .child(value)
                    .child(generator);
                (
                    "Rotate",
                    body,
                    design::button("rotate-secret", "Save new version", ladder, theme, rotate)
                        .kind(Kind::Primary)
                        .busy(busy)
                        .into_any_element(),
                )
            }
            Sheet::Share => {
                let share = cx.listener(|view: &mut Secrets, _: &ClickEvent, _, cx| view.share(cx));
                let choices =
                    div()
                        .flex()
                        .gap(design::space::SM)
                        .children(Permission::ALL.iter().map(|permission| {
                            let permission = *permission;
                            let toggle =
                                cx.listener(move |view: &mut Secrets, _: &ClickEvent, _, cx| {
                                    view.toggle(permission, cx)
                                });
                            design::button(
                                format!("may-{}", permission.said()),
                                permission.said(),
                                ladder,
                                theme,
                                toggle,
                            )
                            .selected(self.sharing.contains(&permission))
                        }));
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(design::space::LG)
                    .child(
                        design::field(
                            Input::new("account", &self.account, "Account number"),
                            ladder,
                            theme,
                        )
                        .label("Account")
                        .mono(),
                    )
                    .child(choices)
                    .child(design::quiet(
                        "Inject lets a run they start see the value.",
                        theme,
                    ));
                (
                    "Share",
                    body,
                    design::button("share-secret", "Share", ladder, theme, share)
                        .kind(Kind::Primary)
                        .busy(busy)
                        .into_any_element(),
                )
            }
        };
        design::sheet("sheet", title, ladder, theme)
            .on_dismiss(dismiss)
            .child(design::sheet_title("sheet-head", title, ladder, theme))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(design::space::LG)
                    .p(design::SHEET_INSET)
                    .child(body)
                    .children(
                        self.failed
                            .clone()
                            .map(|why| div().text_color(theme.danger).child(why)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(design::space::SM)
                            .child(
                                design::button("sheet-cancel", "Cancel", ladder, theme, cancel)
                                    .kind(Kind::Quiet),
                            )
                            .child(div().flex_1().flex().flex_col().child(verb)),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Secrets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let wide = matches!(
            design::width_class(window.viewport_size().width, window.rem_size()),
            design::WidthClass::Wide
        );
        let opened = self.opened_secret();
        let page = self.opened.is_some();
        let list = self.listed(ladder, &theme, cx);
        let shown = self.page(opened, ladder, &theme, cx);
        let listed =
            |secrets: &Reread<Vec<Secret>>| secrets.ready().is_some_and(|it| !it.is_empty());
        let any = listed(&self.mine) || listed(&self.shared);
        let body = match (wide && (page || any), page) {
            (true, opened) => {
                let detail = match opened {
                    true => shown,
                    false => div()
                        .flex_1()
                        .min_w_0()
                        .child(design::empty_state(
                            "no-secret-open",
                            "key-round",
                            "Pick a secret",
                            "Its value, versions and who used it show here.",
                            ladder,
                            &theme,
                        ))
                        .into_any_element(),
                };
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(
                        div()
                            .w(design::widths::SIDE)
                            .flex_none()
                            .flex()
                            .flex_col()
                            .border_r_1()
                            .border_color(theme.border)
                            .child(list),
                    )
                    .child(detail)
                    .into_any_element()
            }
            (false, true) => shown,
            (false, false) => list,
        };
        let sheet = self
            .sheet
            .map(|sheet| self.sheet(sheet, ladder, &theme, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .child(body)
            .children(sheet)
    }
}
