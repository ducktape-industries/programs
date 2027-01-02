//! Who can read an encrypted conversation with an agent, one by one, and what the agent noted of it.
use identity_role::Kind;
use view::accounts::{Holder, Names, Principal};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use conversations_sealed::talk::on_device::{Computer, Talk};
pub(crate) mod words;

/// The sections of one conversation, each `id` its own on the screen.
pub struct Readers<'a> {
    pub id: &'static str,
    pub talk: &'a Talk,
    pub names: &'a Names,
    pub ladder: &'a Ladder,
    pub theme: &'a Theme,
}

/// Whose a computer is: its owner's, or the manager's of an account that is the computer itself.
fn whose(names: &Names, computer: &Computer) -> Option<u64> {
    let owner = computer.owner?;
    if names.holder(&computer.node) != Holder::Account(owner) {
        return Some(owner);
    }
    match names.kind(&Principal::Account(owner)) {
        Some(Kind::Program { manager, .. }) => Some(*manager).filter(|manager| *manager != owner),
        _ => None,
    }
}

/// Empty until its names are read, so that no line moves as they come.
fn named(names: &Names, computer: &Computer) -> String {
    let member = |account| {
        let name = names.member(&Principal::Account(account));
        Some(name).filter(|name| !name.is_empty())
    };
    let name = match names.holder(&computer.node) {
        Holder::Coming => None,
        Holder::Account(account) => member(account),
        Holder::Nobody => Some(design::short_hex(&abi::hex(&computer.node))),
    };
    let owner = whose(names, computer);
    let owned = owner.map(member);
    match (name, owned) {
        (Some(name), None) => words::computer(None, &name),
        (Some(name), Some(Some(owner))) => words::computer(Some(&owner), &name),
        (None, _) | (_, Some(None)) => String::new(),
    }
}

impl Readers<'_> {
    fn part(&self, part: &str) -> String {
        format!("{}-{part}", self.id)
    }

    fn agent(&self) -> String {
        let agent = Principal::Account(self.talk.stands.agent);
        self.names.member(&agent)
    }

    fn muted(&self, said: impl Into<SharedString>) -> Div {
        let said: SharedString = said.into();
        div()
            .min_w_0()
            .text_type(design::text::SECONDARY)
            .text_color(self.theme.muted)
            .child(said)
    }

    fn head(&self, part: &str, said: Words) -> impl IntoElement + use<> {
        design::row_title(said, self.ladder, self.theme)
            .id(self.part(part))
            .font_weight(FontWeight::MEDIUM)
            .role(Role::Heading)
            .aria_level(2)
    }

    fn section(&self, part: &str) -> Stateful<Div> {
        design::section(self.theme)
            .id(self.part(part))
            .flex()
            .flex_col()
            .gap(design::space::SM)
    }

    fn reader(&self, title: impl Into<SharedString>, about: Vec<SharedString>) -> Div {
        let title: SharedString = title.into();
        let about = about.into_iter().map(|about| self.muted(about));
        div()
            .flex()
            .flex_col()
            .child(design::row_title(title, self.ladder, self.theme))
            .children(about)
    }

    pub fn who_can_read(&self) -> Stateful<Div> {
        let (agent, talk) = (self.agent(), self.talk);
        let computers = talk.computers.iter();
        let computers = computers.map(|computer| named(self.names, computer).into());
        let how = match talk.computers.is_empty() {
            true => words::NO_COMPUTER_ANSWERS,
            false => words::READS_WHILE_IT_WORKS,
        };
        let how = SharedString::from(how.said());
        self.section("readers")
            .child(self.head("readers-title", words::WHO_CAN_READ))
            .child(self.reader(
                words::YOU_READ.said(),
                vec![words::on_your_devices(&agent).into()],
            ))
            .child(self.reader(
                words::COMPUTER_THAT_ANSWERS.said(),
                computers.chain([how]).collect(),
            ))
            .child(self.reader(
                talk.stands.provider.clone(),
                vec![words::runs_the_model(&agent).into()],
            ))
            .child(self.muted(words::EVERYONE_ELSE_SEES))
            .child(self.muted(words::everyone_still_reads(&agent)))
    }

    /// Both, where nothing follows them: a rule stands between them and none under the last.
    pub fn alone(&self, clear: impl IntoElement) -> Vec<Stateful<Div>> {
        let who = self.who_can_read();
        match self.notes(clear) {
            Some(notes) => vec![who, notes.border_b_0()],
            None => vec![who.border_b_0()],
        }
    }

    /// What the agent noted, over the button that clears it; None where it noted nothing.
    pub fn notes(&self, clear: impl IntoElement) -> Option<Stateful<Div>> {
        let notes = self.talk.stands.notes.as_ref()?;
        let lines = notes.lines().map(|line| div().child(line.to_owned()));
        let lines = div()
            .flex()
            .flex_col()
            .text_type(self.ladder.body)
            .children(lines);
        let notes = self
            .section("notes")
            .child(self.head("notes-title", words::NOTES))
            .child(self.muted(words::notes_about(&self.agent())))
            .child(lines)
            .child(div().flex().child(clear));
        Some(notes)
    }
}
