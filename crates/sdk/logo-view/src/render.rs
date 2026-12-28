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
            let tile = design::placeholder::bar(theme.surface_raised).size(ladder.control * 2.);
            let tile = div().child(tile);
            let id = "profile-loading";
            return page.child(design::placeholder::region(id, "Reading the logo", tile));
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
        let name = self.network();
        let letter = (name.chars().take(1))
            .flat_map(char::to_uppercase)
            .collect::<String>();
        let sees = match self.takes_it_off() {
            true => format!("Everyone on this network will see the letter {letter} in its place."),
            false => "Everyone on this network sees this logo.".to_owned(),
        };
        let tile = match logo {
            Some(id) => {
                let (before, letter) = (self.before, letter);
                let comes = move || match before {
                    Some(before) => picture(&before).into_any_element(),
                    None => standing(&letter),
                };
                tile.role(Role::Image)
                    .aria_label(format!("The logo of {name}"))
                    .child(picture(id).with_loading(comes))
            }
            None => tile
                .role(Role::Image)
                .aria_label(format!(
                    "{name} has no logo, and the letter {letter} stands for it"
                ))
                .child(letter),
        };
        let problem = match &self.edit {
            Edit::Failed(message) => {
                let line = design::quiet(message.clone(), theme).id("profile-problem");
                Some(design::alerted(line))
            }
            _ => None,
        };
        let page = page.child(tile).children(problem);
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
        let row = div().flex().flex_wrap().gap(space::SM);
        let row = match self.takes_it_off() {
            true => row
                .child(self.removes(ladder, theme, cx))
                .child(self.keeps(ladder, theme, cx)),
            false => row
                .child(self.changes(logo.is_some(), ladder, theme, cx))
                .children(self.second(logo.is_some(), ladder, theme, cx)),
        };
        page.child(design::quiet(sees, theme)).child(row)
    }

    fn takes_it_off(&self) -> bool {
        let Some(shown) = self.shown_logo() else {
            return false;
        };
        match self.edit {
            Edit::AskingToRemove(asked) => asked == shown,
            Edit::Saving { removes, .. } => removes,
            _ => false,
        }
    }

    fn is_free(&self) -> bool {
        matches!(
            self.edit,
            Edit::Idle | Edit::Failed(_) | Edit::AskingToRemove(_)
        )
    }

    fn removes(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let clear = cx.listener(|editor, _: &ClickEvent, _, cx| editor.save(None, cx));
        design::button("remove-yes", "Remove", ladder, theme, clear)
            .named("Remove the network logo")
            .kind(Kind::Danger)
            .busy(matches!(self.edit, Edit::Saving { .. }))
            .into_any_element()
    }

    fn keeps(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let keep = cx.listener(|editor, _: &ClickEvent, _, cx| editor.cancel(cx));
        design::button("remove-no", "Keep", ladder, theme, keep)
            .named("Keep the network logo")
            .kind(Kind::Quiet)
            .enabled(matches!(self.edit, Edit::AskingToRemove(_)))
            .into_any_element()
    }

    /// The press that puts a picture up says in its own place how far it is.
    fn changes(
        &self,
        has_a_logo: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pick = cx.listener(|editor, _: &ClickEvent, _, cx| editor.pick(cx));
        let (rests, named) = match has_a_logo {
            true => ("Change…", "Change the network logo"),
            false => ("Choose image…", "Choose image for the network logo"),
        };
        let goes = match &self.edit {
            Edit::Picking { .. } => Some("Choosing"),
            Edit::Uploading { .. } => Some("Uploading"),
            Edit::Saving { removes: false, .. } => Some("Saving"),
            _ => None,
        };
        design::button("change", goes.unwrap_or(rests), ladder, theme, pick)
            .named(goes.unwrap_or(named))
            .kind(Kind::Outline)
            .turns([rests, "Choosing", "Uploading", "Saving"])
            .busy(goes.is_some())
            .enabled(self.is_free() | goes.is_some())
            .into_any_element()
    }

    /// Beside a picture that is going up, the way out of it, which stays there until it is saved
    /// and is over once it is being saved. Else what takes the logo off.
    fn second(
        &self,
        has_a_logo: bool,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let goes_up = matches!(
            self.edit,
            Edit::Uploading { .. } | Edit::Saving { removes: false, .. }
        );
        if goes_up {
            let cancel = cx.listener(|editor, _: &ClickEvent, _, cx| editor.cancel(cx));
            let cancel = design::button("cancel", "Cancel", ladder, theme, cancel)
                .kind(Kind::Outline)
                .enabled(matches!(self.edit, Edit::Uploading { .. }));
            return Some(cancel.into_any_element());
        }
        let ask = cx.listener(|editor, _: &ClickEvent, _, cx| editor.ask_to_remove(cx));
        let remove = design::button("remove", "Remove", ladder, theme, ask)
            .named("Remove the network logo")
            .kind(Kind::Outline)
            .enabled(self.is_free());
        has_a_logo.then(|| remove.into_any_element())
    }
}

fn picture(id: &Digest) -> view::Img {
    blob_img(vec![format!("sha256:{}", abi::hex(id))])
        .size_full()
        .object_fit(ObjectFit::Contain)
}

fn standing(letter: &str) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(letter.to_owned())
        .into_any_element()
}
