//! The logo and what may be done with it, for a page to put under a head of its own.
use super::*;
use view::design::{Kind, Ladder, space};
use view::{Div, Stateful};

impl Render for Logo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        self.body(&ladder, &theme, cx)
    }
}

impl Logo {
    fn body(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let page = div()
            .id("logo")
            .relative()
            .flex()
            .flex_col()
            .items_start()
            .gap(space::BLOCK)
            .child(self.results.told(cx));
        let error = self.shown.failed().or_else(|| self.access.failed());
        if let Some(error) = error {
            let retry = cx.listener(|editor, _: &ClickEvent, _, cx| editor.read_again(cx));
            let words = design::sentence(error);
            let refused = design::refused("profile", words, ladder, theme, retry);
            return page.child(refused.px_0());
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
        let name = self.network();
        let tile = match logo {
            Some(id) => tile
                .role(Role::Image)
                .aria_label(format!("The logo of {name}"))
                .child(
                    blob_img(vec![format!("sha256:{}", abi::hex(id))])
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                ),
            None => {
                let letter = (name.chars().take(1))
                    .flat_map(char::to_uppercase)
                    .collect::<String>();
                tile.role(Role::Image)
                    .aria_label(format!(
                        "{name} has no logo, and the letter {letter} stands for it"
                    ))
                    .child(letter)
            }
        };
        let mut page = page.child(tile);
        match &self.edit {
            Edit::Failed(message) => {
                let line = design::quiet(message.clone(), theme).id("profile-problem");
                page = page.child(design::alerted(line));
            }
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
        let (label, named) = match logo {
            Some(_) => ("Change…", "Change the network logo"),
            None => ("Choose image…", "Choose image for the network logo"),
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
                .child(
                    design::button("change", label, ladder, theme, pick)
                        .named(named)
                        .kind(Kind::Outline),
                )
                .when(logo.is_some(), |row| {
                    row.child(
                        design::button("remove", "Remove", ladder, theme, clear)
                            .named("Remove the network logo")
                            .kind(Kind::Outline),
                    )
                }),
        )
    }
}
