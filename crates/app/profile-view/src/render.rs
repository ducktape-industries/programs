//! The same network profile on desktop and phone, with actions only for current owners.
use super::*;
use view::design::{Kind, Ladder, Nav, space};
use view::{Div, Stateful};

const TITLE: &str = "Network logo";

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let name = self
            .session
            .chain_id
            .parse::<ducklink::ChainId>()
            .map(|chain| chain.label)
            .unwrap_or_else(|_| self.session.chain_id.clone());
        if ladder.touch {
            let logo = self.logo(name.clone(), None, &ladder, &theme, cx);
            return design::page("profile-page", TITLE, Nav::Child, &ladder, &theme)
                .caption(name)
                .child(logo)
                .into_any_element();
        }
        let head = div()
            .flex()
            .flex_col()
            .gap(space::XXS)
            .child(design::quiet(name.clone(), &theme))
            .child(design::heading("profile-title", TITLE, 1, &theme));
        self.logo(name, Some(head), &ladder, &theme, cx)
            .into_any_element()
    }
}

impl Editor {
    fn logo(
        &self,
        name: String,
        head: Option<Div>,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let page = div()
            .id("profile")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_start()
            .p(space::BLOCK)
            .gap(space::BLOCK)
            .bg(theme.background)
            .text_color(theme.foreground)
            .children(head);
        let error = self.logo.failed().or_else(|| self.access.failed());
        if let Some(error) = error {
            return page.child(design::quiet(design::sentence(error), theme));
        }
        let (Some(logo), Some(access)) = (self.logo.ready(), self.access.ready()) else {
            return page.child(design::waiting("profile-loading", "Loading", theme));
        };
        if *access == Access::Unsupported {
            return page.child(design::quiet("This network does not support logos.", theme));
        }
        let tile = div()
            .id("profile-mark")
            .flex_none()
            .size(ladder.control * 2.)
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.surface_raised);
        if matches!(self.edit, Edit::Uploading { .. }) {
            let cancel = cx.listener(|editor, _: &ClickEvent, _, cx| editor.cancel(cx));
            return page
                .child(tile.child(design::spinner("uploading", "Uploading", theme)))
                .child(design::waiting("profile-uploading", "Uploading", theme))
                .child(design::quiet(
                    "The current logo stays until this one is saved.",
                    theme,
                ))
                .child(
                    design::button("cancel", "Cancel", ladder, theme, cancel).kind(Kind::Outline),
                );
        }
        let tile = match logo {
            Some(id) => tile.child(
                blob_img(vec![format!("sha256:{}", abi::hex(id))])
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            ),
            None => tile.child(
                name.chars()
                    .take(1)
                    .flat_map(char::to_uppercase)
                    .collect::<String>(),
            ),
        };
        let mut page = page.child(tile);
        match &self.edit {
            Edit::Failed(message) => page = page.child(design::quiet(message.clone(), theme)),
            Edit::Picking { .. } => {
                return page.child(design::waiting(
                    "profile-picking",
                    "Choosing an image",
                    theme,
                ));
            }
            Edit::Saving { .. } => {
                return page.child(design::waiting("profile-saving", "Saving", theme));
            }
            Edit::Idle | Edit::Uploading { .. } => {}
        }
        if *access == Access::Unowned {
            return page.child(design::quiet(
                "Nobody may change the logo yet: this network has named no owners. Its validators' vote names them.",
                theme,
            ));
        }
        if !matches!(access, Access::Membership { member: true, .. }) {
            return page.child(design::quiet(
                "Only the network’s owners can change the logo.",
                theme,
            ));
        }
        let pick = cx.listener(|editor, _: &ClickEvent, _, cx| editor.pick(cx));
        let clear = cx.listener(|editor, _: &ClickEvent, _, cx| editor.save(None, cx));
        let label = if logo.is_some() {
            "Change…"
        } else {
            "Choose image…"
        };
        page.child(design::quiet(
            "Everyone on this network sees this logo.",
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(space::SM)
                .child(design::button("change", label, ladder, theme, pick).kind(Kind::Outline))
                .when(logo.is_some(), |row| {
                    row.child(
                        design::button("remove", "Remove", ladder, theme, clear)
                            .kind(Kind::Outline),
                    )
                }),
        )
    }
}
