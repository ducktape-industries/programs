//! The logo and introduction, and the controls their owners see.
use view::design::{Kind, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::logo::{Access, Digest, Edit, Logo};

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
            .w_full()
            .relative()
            .flex()
            .flex_col()
            .items_start()
            .gap(space::BLOCK)
            .child(self.results.told(cx));
        let error = self
            .shown
            .failed()
            .or(self.shown.refused())
            .or(self.access.failed())
            .or(self.access.refused());
        if let Some(error) = error {
            let retry = cx.listener(|editor, _: &ClickEvent, _, cx| editor.read_again(cx));
            let words = design::sentence(error);
            let refused = design::refused("profile", words, ladder, theme, retry);
            return page.child(refused.px_0());
        }
        let (Some(shown), Some(permissions)) = (self.shown.ready(), self.access.ready()) else {
            let tile = design::placeholder::bar(theme.surface_raised).size(ladder.control * 2.);
            let tile = div().child(tile);
            let id = "profile-loading";
            return page.child(design::placeholder::region(id, say!(reading_logo), tile));
        };
        let owner = matches!(permissions.access, Access::Membership { member: true, .. });
        let page = match (permissions.bio, owner) {
            (true, true) => page.child(self.introduction(&shown.bio, ladder, theme, cx)),
            (true, false) => page.child(div().child(shown.bio.clone())),
            _ => page,
        };
        let logo = &shown.logo;
        let access = &permissions.access;
        if !permissions.logo {
            return page.child(design::quiet(say!(this_network_does_not_support), theme));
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
            true => say!(everyone_will_see_letter, letter),
            false => say!(everyone_on_this_network_sees).to_owned(),
        };
        let tile = match logo {
            Some(id) => {
                let (before, letter) = (self.before, letter);
                let comes = move || match before {
                    Some(before) => picture(&before).into_any_element(),
                    None => standing(&letter),
                };
                tile.role(Role::Image)
                    .aria_label(say!(logo_of_name, name))
                    .child(picture(id).with_loading(comes))
            }
            None => tile
                .role(Role::Image)
                .aria_label(say!(name_has_no_logo_and, name, letter))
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
            return page.child(design::quiet(say!(nobody_may_change_logo_yet), theme));
        }
        if !owner {
            return page.child(design::quiet(say!(only_networks_owners_can_change), theme));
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
        design::button("remove-yes", say!(remove), ladder, theme, clear)
            .named(say!(remove_network_logo))
            .kind(Kind::Danger)
            .busy(matches!(self.edit, Edit::Saving { .. }))
            .into_any_element()
    }

    fn keeps(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let keep = cx.listener(|editor, _: &ClickEvent, _, cx| editor.cancel(cx));
        design::button("remove-no", say!(keep), ladder, theme, keep)
            .named(say!(keep_network_logo))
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
            true => (say!(change), say!(change_network_logo)),
            false => (say!(choose_image), say!(choose_image_for_network_logo)),
        };
        let goes = match &self.edit {
            Edit::Picking { .. } => Some(say!(choosing)),
            Edit::Uploading { .. } => Some(say!(uploading)),
            Edit::Saving { removes: false, .. } => Some(say!(saving)),
            _ => None,
        };
        design::button("change", goes.unwrap_or(rests), ladder, theme, pick)
            .named(goes.unwrap_or(named))
            .kind(Kind::Outline)
            .turns([rests, say!(choosing), say!(uploading), say!(saving)])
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
            let cancel = design::button("cancel", say!(cancel), ladder, theme, cancel)
                .kind(Kind::Outline)
                .enabled(matches!(self.edit, Edit::Uploading { .. }));
            return Some(cancel.into_any_element());
        }
        let ask = cx.listener(|editor, _: &ClickEvent, _, cx| editor.ask_to_remove(cx));
        let remove = design::button("remove", say!(remove), ladder, theme, ask)
            .named(say!(remove_network_logo))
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
