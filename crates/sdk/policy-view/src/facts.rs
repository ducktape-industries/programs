//! One policy as its page and an item's sheet say it: its owner and who may write by it, each a link to
//! their page, and whether it is still in use.
use ownership_role::{Party, Policy, Writers};
use view::accounts::Names;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Screens, policy_name};

const OWNER: Words = crate::sentences::owner;
const POLICY: Words = crate::sentences::policy;
const CAN_EDIT: Words = crate::sentences::can_edit;
const STATE: Words = crate::sentences::state;
const IN_USE: Words = crate::sentences::in_use;
const RETIRED: Words = crate::sentences::retired;
const ANYONE: Words = crate::sentences::anyone;

pub struct Facts<'a> {
    pub policy: &'a Policy,
    pub reader: Option<&'a Party>,
    pub names: &'a Names,
    pub screens: &'a Screens,
    /// The chain its links are minted on.
    pub chain: &'a str,
}

pub fn parties(policy: &Policy) -> Vec<Party> {
    let mut parties = vec![policy.owner.clone()];
    if let Writers::Listed(listed) = &policy.write {
        parties.extend(
            listed
                .iter()
                .filter(|listed| **listed != policy.owner)
                .cloned(),
        );
    }
    parties
}

pub(crate) fn editors(policy: &Policy) -> Option<Vec<Party>> {
    match policy.write {
        Writers::Anyone => None,
        Writers::Owner => Some(vec![policy.owner.clone()]),
        Writers::Listed(_) => Some(parties(policy)),
    }
}

fn key_of(party: &Party) -> String {
    match party {
        Party::Account(number) => format!("account-{number}"),
        Party::Group(group) => format!("group-{group}"),
        Party::Program(program) => format!("program-{program}"),
        Party::Vote => "vote".to_owned(),
    }
}

fn after_each(count: usize) -> impl Iterator<Item = Option<String>> {
    (0..count).rev().map(|left| match left {
        0 => None,
        1 => Some(format!(" {}", say!(and))),
        _ => Some(",".to_owned()),
    })
}

fn caption(text: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text)
}

fn fact(
    id: String,
    title: Words,
    value: impl IntoElement,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::row(id, ladder, theme)
        .flex_none()
        .child(design::row_title(title, ladder, theme).flex_none())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_end()
                .text_right()
                .child(value),
        )
}

impl Facts<'_> {
    fn link(&self, party: &Party) -> Option<String> {
        self.screens.party(self.chain, party)
    }

    pub fn render(&self, id: &str, ladder: &Ladder, theme: &Theme) -> Div {
        let policy = self.policy;
        let owner = self.mention(
            format!("{id}/owner/link"),
            &policy.owner,
            None,
            ladder,
            theme,
        );
        let name = policy_name(policy, self.reader);
        let name = caption(format!("{name} · #{}", policy.id), ladder, theme);
        let editors = self.editors(id, ladder, theme);
        let state = self.state(id, ladder, theme);
        div()
            .flex()
            .flex_col()
            .child(fact(format!("{id}/owner"), OWNER, owner, ladder, theme))
            .child(fact(format!("{id}/name"), POLICY, name, ladder, theme))
            .child(fact(
                format!("{id}/editors"),
                CAN_EDIT,
                editors,
                ladder,
                theme,
            ))
            .child(fact(format!("{id}/state"), STATE, state, ladder, theme))
    }

    fn editors(&self, id: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
        let Some(parties) = editors(self.policy) else {
            return caption(ANYONE.to_owned(), ladder, theme).into_any_element();
        };
        if ladder.touch {
            let named = self.in_words(format!("{id}/editors/named"), &parties, theme);
            return named.text_type(ladder.secondary).into_any_element();
        }
        let after = after_each(parties.len());
        let parties = parties.iter().zip(after).map(|(party, after)| {
            let link = format!("{id}/editor/{}", key_of(party));
            self.mention(link, party, after, ladder, theme)
        });
        let named = div().flex().flex_wrap().items_center().justify_end();
        named
            .gap_x(design::space::XXS)
            .children(parties)
            .into_any_element()
    }

    fn mention(
        &self,
        id: String,
        party: &Party,
        after: Option<String>,
        ladder: &Ladder,
        theme: &Theme,
    ) -> AnyElement {
        let words = crate::party(party, self.names);
        let after = after.map(|after| caption(after, ladder, theme));
        match self.link(party) {
            Some(href) => design::link(id, words.clone(), href, ladder, theme)
                .aria_label(words)
                .justify_end()
                .children(after)
                .into_any_element(),
            None => caption(words, ladder, theme)
                .flex()
                .children(after)
                .into_any_element(),
        }
    }

    fn in_words(&self, id: String, parties: &[Party], theme: &Theme) -> InteractiveText {
        let mut words = String::new();
        let mut names = Vec::new();
        let mut links = Vec::new();
        for (party, after) in parties.iter().zip(after_each(parties.len())) {
            if !words.is_empty() {
                words.push(' ');
            }
            let from = words.len();
            words.push_str(&crate::party(party, self.names));
            if let Some(link) = self.link(party) {
                names.push(from..words.len());
                links.push(link);
            }
            words.push_str(&after.unwrap_or_default());
        }
        InteractiveText::new(id, StyledText::new(words))
            .on_click(names, move |at, _, cx| cx.host().open_link(&links[at]))
            .text_color(theme.muted)
    }

    fn state(&self, id: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
        let retired = design::badge(
            format!("{id}/retired"),
            RETIRED,
            ladder,
            theme.muted,
            theme.surface,
        );
        match (self.policy.retired, self.policy.switched_to) {
            (_, Some(to)) => {
                let said = say!(replaced_by_to, to);
                let link = match self.screens.policy(self.chain, to) {
                    Some(href) => design::link(format!("{id}/replaced"), said, href, ladder, theme)
                        .into_any_element(),
                    None => caption(said, ladder, theme).into_any_element(),
                };
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::XS)
                    .child(retired)
                    .child(link)
                    .into_any_element()
            }
            (true, None) => retired.into_any_element(),
            (false, None) => design::badge(
                format!("{id}/in-use"),
                IN_USE,
                ladder,
                theme.success,
                theme.success_soft,
            )
            .into_any_element(),
        }
    }
}
