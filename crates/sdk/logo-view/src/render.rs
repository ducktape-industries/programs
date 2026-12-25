//! The logo and what may be done with it, for a page to put under a head of its own.
use super::*;
use view::design::{Kind, Ladder, space};
use view::{Div, Stateful};

impl Render for Logo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        self.body(&ladder, &theme, cx)
    }
}

impl Logo {
    fn body(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let page = div()
            .id("logo")
            .flex()
            .flex_col()
            .items_start()
            .gap(space::BLOCK);
        let error = self.shown.failed().or_else(|| self.access.failed());
        if let Some(error) = error {
            return page.child(design::quiet(design::sentence(error), theme));
        }
        let (Some(logo), Some(access)) = (self.shown.ready(), self.access.ready()) else {
            return page.child(design::waiting("profile-loading", "Reading", theme));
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
                self.network()
                    .chars()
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
