//! Reporting a message or an account to whoever runs the network, blocking someone, and
//! suspending an account: the dialogs and the ops they send, once for every view that offers
//! them. A view holds one `Trust`, an entity that sends and hears for itself.

#[macro_use(as_is, say)]
extern crate view as _;

mod dialog;
pub mod words;

#[cfg(test)]
mod tests;

use std::future::Future;
use std::pin::Pin;

use identity_role::act;
use resource_trait::Resource;
use view::design::{self, Kind, Ladder, space};
use view::host::Ended;
use view::prelude::*;
use view::{Div, Stateful};

pub use dialog::{Dialog, over as dialog_over};

const NOTE: &str = "trust-note";
const CANCEL: &str = "trust-cancel";
const CONFIRM: &str = "trust-confirm";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Someone {
    pub account: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub resource: Resource,
    pub seq: u64,
    pub author: String,
    pub text: String,
    // its words are kept from the network, so those who run it read the note alone
    pub sealed: bool,
    // whom the dialog that says the report was sent offers to block
    pub by: Option<Someone>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum About {
    Message(Message),
    Account(Someone),
}

impl About {
    fn someone(&self) -> Option<&Someone> {
        match self {
            About::Message(message) => message.by.as_ref(),
            About::Account(who) => Some(who),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asking {
    Report(About),
    Sent(About),
    Block(Someone),
    Suspend(Someone),
}

// Whom or what an act is about: how it ended is told of that alone.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Whom {
    Account(u64),
    Message(Resource, u64),
}

impl Asking {
    fn whom(&self) -> Whom {
        match self {
            Asking::Report(About::Message(message)) | Asking::Sent(About::Message(message)) => {
                Whom::Message(message.resource.clone(), message.seq)
            }
            Asking::Report(About::Account(who))
            | Asking::Sent(About::Account(who))
            | Asking::Block(who)
            | Asking::Suspend(who) => Whom::Account(who.account),
        }
    }
}

enum Stands {
    Out,
    Refused(String),
    InDoubt(String),
}

struct Act {
    whom: Whom,
    stands: Stands,
}

/// An act about `account` landed. What it did shows once the view that holds its button has read it.
pub struct Landed {
    pub account: u64,
}

impl EventEmitter<Landed> for Trust {}

/// How a report is sent, by the view of the program that takes it: what it is about, the message of it
/// where it is one, and the note.
pub type Sends =
    fn(Host, Resource, Option<u64>, Option<String>) -> Pin<Box<dyn Future<Output = Ended>>>;

#[derive(Default)]
pub struct Trust {
    asking: Option<Asking>,
    note: TextField,
    acts: Vec<Act>,
    landed: design::Results,
    sends: Option<Sends>,
}

impl Trust {
    pub fn reporting_by(sends: Sends) -> Trust {
        Trust {
            sends: Some(sends),
            ..Trust::default()
        }
    }

    pub fn is_open(&self) -> bool {
        self.asking.is_some()
    }

    pub fn is_busy(&self, account: u64) -> bool {
        self.is_out(&Whom::Account(account))
    }

    // why the last act about `account` did not go through, where no open dialog says it
    pub fn problem(&self, account: u64) -> Option<&str> {
        let whom = Whom::Account(account);
        let asked = self.asking.as_ref().map(Asking::whom);
        self.said(&whom).filter(|_| asked != Some(whom))
    }

    pub fn ask(&mut self, asking: Asking, window: &mut Window, cx: &mut Context<Self>) {
        let whom = asking.whom();
        if self.is_out(&whom) {
            return;
        }
        let first = match asking {
            Asking::Report(_) => NOTE,
            Asking::Sent(_) => CONFIRM,
            Asking::Block(_) | Asking::Suspend(_) => CANCEL,
        };
        self.forget(&whom);
        self.asking = Some(asking);
        self.note = TextField::default();
        window.focus(first);
        cx.notify();
    }

    // An act under way holds its dialog, so its refusal has somewhere to be read.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        let whom = self.asking.as_ref().map(Asking::whom);
        if whom.is_some_and(|whom| !self.is_out(&whom)) {
            self.leave(cx);
        }
    }

    // Lets go of the dialog as what it is about leaves the screen. An act under way goes on, and
    // its refusal is told where its account is shown next.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.take() else {
            return;
        };
        let whom = asking.whom();
        if !self.is_out(&whom) {
            self.forget(&whom);
        }
        cx.notify();
    }

    pub fn unblock(&mut self, account: u64, cx: &mut Context<Self>) {
        let unblock = act::Block {
            account,
            blocked: false,
        };
        let (host, done) = (cx.host(), words::UNBLOCKED.to_owned());
        self.send(
            Whom::Account(account),
            move || host.act(unblock),
            None,
            done,
            cx,
        );
    }

    pub fn resume(&mut self, account: u64, cx: &mut Context<Self>) {
        let resume = act::Pause {
            account,
            paused: false,
        };
        let (host, done) = (cx.host(), words::RESUMED.to_owned());
        self.send(
            Whom::Account(account),
            move || host.act(resume),
            None,
            done,
            cx,
        );
    }

    fn act_on(&self, whom: &Whom) -> Option<&Stands> {
        let act = self.acts.iter().find(|act| act.whom == *whom);
        act.map(|act| &act.stands)
    }

    fn is_out(&self, whom: &Whom) -> bool {
        matches!(self.act_on(whom), Some(Stands::Out))
    }

    fn said(&self, whom: &Whom) -> Option<&str> {
        match self.act_on(whom)? {
            Stands::Refused(said) | Stands::InDoubt(said) => Some(said),
            Stands::Out => None,
        }
    }

    fn forget(&mut self, whom: &Whom) {
        self.acts.retain(|act| act.whom != *whom);
    }

    // What the open dialog's own verb does.
    fn act(&mut self, cx: &mut Context<Self>) {
        let Some(asking) = self.asking.clone() else {
            return;
        };
        let whom = asking.whom();
        match asking {
            Asking::Report(about) => {
                let Some(sends) = self.sends else {
                    return;
                };
                let note = self.note.text().trim().to_owned();
                let note = Some(note).filter(|note| !note.is_empty());
                let next = Some(Asking::Sent(about.clone()));
                let host = cx.host();
                let reported = move || async move {
                    let (resource, seq) = match about {
                        About::Message(message) => (message.resource, Some(message.seq)),
                        About::Account(who) => match host.seated(abi::role::IDENTITY).await {
                            Ok(Some(program)) => (account(&program, who.account), None),
                            Ok(None) => return Ended::Unsent(nobody_keeps_accounts()),
                            Err(refusal) => return Ended::Unsent(refusal),
                        },
                    };
                    sends(host, resource, seq, note).await
                };
                self.send(whom, reported, next, words::SENT.to_owned(), cx);
            }
            Asking::Block(who) => {
                let block = act::Block {
                    account: who.account,
                    blocked: true,
                };
                let (host, done) = (cx.host(), words::blocked_now(&who.name));
                self.send(whom, move || host.act(block), None, done, cx);
            }
            Asking::Suspend(who) => {
                let suspend = act::Pause {
                    account: who.account,
                    paused: true,
                };
                let (host, done) = (cx.host(), words::suspended_now(&who.name));
                self.send(whom, move || host.act(suspend), None, done, cx);
            }
            Asking::Sent(_) => self.close(cx),
        }
    }

    fn send<E: Future<Output = Ended> + 'static>(
        &mut self,
        whom: Whom,
        sent: impl FnOnce() -> E,
        next: Option<Asking>,
        done: String,
        cx: &mut Context<Self>,
    ) {
        if self.is_out(&whom) {
            return;
        }
        self.forget(&whom);
        self.acts.push(Act {
            whom: whom.clone(),
            stands: Stands::Out,
        });
        cx.notify();
        let from = self.asking.clone();
        cx.hear(sent(), move |trust, ended, cx| {
            trust.forget(&whom);
            cx.notify();
            if ended.is_declined() {
                return;
            }
            match (design::ended(&ended), ended) {
                (None, _) => {
                    trust.landed.say(done);
                    if trust.asking == from {
                        trust.asking = next;
                    }
                    if let Whom::Account(account) = whom {
                        cx.emit(Landed { account });
                    }
                }
                (Some(said), Ended::Unknown) => trust.acts.push(Act {
                    whom,
                    stands: Stands::InDoubt(said),
                }),
                (Some(said), _) => trust.acts.push(Act {
                    whom,
                    stands: Stands::Refused(said),
                }),
            }
        })
        .detach();
    }
}

fn nobody_keeps_accounts() -> Error {
    Error::new(
        "not_found",
        as_is!(
            "no program of this network keeps its accounts, so an account cannot be reported here"
        ),
    )
}

/// An account as what a report is about, kept by `program`, which fills the role `identity`.
pub fn account(program: &str, number: u64) -> Resource {
    Resource {
        program: program.to_owned(),
        kind: "account".to_owned(),
        id: number.to_string(),
    }
}

/// The account a report is about where it is about one that `program` keeps.
pub fn account_of(program: &str, resource: &Resource) -> Option<u64> {
    let number = resource.id.parse().ok()?;
    (account(program, number) == *resource).then_some(number)
}

// The open dialog over `screen`, `chain`'s network named in it.
pub fn over(
    trust: &Entity<Trust>,
    screen: impl IntoElement,
    (chain, fit_base): (&str, bool),
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> AnyElement {
    let dialog = drawn(trust, design::network_called(chain), ladder, theme, cx);
    let held = trust.clone();
    let dismiss = move |_: &(), _: &mut Window, cx: &mut App| held.update(cx, Trust::close);
    dialog::over("trust-overlay", screen, dialog, fit_base, theme, dismiss)
}

pub fn told(trust: &Entity<Trust>, cx: &App) -> Option<Stateful<Div>> {
    let held = trust.get();
    (!held.is_open()).then(|| held.landed.told_in("trust-told", cx))
}

fn drawn(
    trust: &Entity<Trust>,
    network: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &App,
) -> Option<Dialog> {
    let held = trust.get();
    let asking = held.asking.as_ref()?;
    let whom = asking.whom();
    let is_out = held.is_out(&whom);
    let is_in_doubt = matches!(held.act_on(&whom), Some(Stands::InDoubt(_)));
    let said = held.said(&whom).map(str::to_owned);
    let on = trust.clone();
    let cancel = move |_: &ClickEvent, _: &mut Window, cx: &mut App| on.update(cx, Trust::close);
    let on = trust.clone();
    let run = move |_: &ClickEvent, _: &mut Window, cx: &mut App| on.update(cx, Trust::act);
    let quiet = design::button(CANCEL, words::CANCEL, ladder, theme, cancel)
        .kind(Kind::Quiet)
        .enabled(!is_out);
    let verb = |label: Words, kind: Kind| {
        design::button(CONFIRM, label, ladder, theme, run)
            .kind(kind)
            .enabled(!is_in_doubt)
            .busy(is_out)
    };
    let titled = |title: String| Dialog::new("trust-dialog", title, ladder, theme);
    let dialog = match asking {
        Asking::Report(about) => {
            let (title, why) = match about {
                About::Message(message) => (
                    words::REPORT_THIS_MESSAGE.to_owned(),
                    match message.sealed {
                        true => words::who_sees_a_sealed_message(network),
                        false => words::who_sees_a_message(network),
                    },
                ),
                About::Account(who) => (
                    words::report(&who.name),
                    words::who_sees_an_account(network),
                ),
            };
            let note = Textarea::new(NOTE, &held.note, words::NOTE).disabled(is_out);
            let dialog = titled(title).says(why, ladder, theme);
            let dialog = match about {
                About::Message(message) => {
                    dialog.holds(quoted(&message.author, &message.text, ladder, theme))
                }
                About::Account(_) => dialog,
            };
            dialog
                .holds(design::field(note, ladder, theme).label(words::NOTE))
                .refused(said.as_ref(), "trust-refused", ladder, theme)
                .verbs(quiet, verb(words::SEND, Kind::Primary))
        }
        Asking::Sent(about) => {
            let message = matches!(about, About::Message(_));
            let block = about.someone().cloned().map(|who| {
                let label = words::block(&who.name);
                let on = trust.clone();
                let block = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    let asking = Asking::Block(who.clone());
                    on.update(cx, |trust, cx| trust.ask(asking, window, cx));
                };
                design::button("trust-sent-block", label, ladder, theme, block).kind(Kind::Outline)
            });
            titled(words::SENT.to_owned())
                .says(words::what_they_can_do(network, message), ladder, theme)
                .verbs(div().children(block), verb(words::DONE, Kind::Primary))
        }
        Asking::Block(who) => titled(words::ask_block(&who.name))
            .says(words::WHAT_A_BLOCK_DOES, ladder, theme)
            .refused(said.as_ref(), "trust-refused", ladder, theme)
            .verbs(quiet, verb(words::BLOCK, Kind::Primary)),
        Asking::Suspend(who) => titled(words::ask_suspend(&who.name))
            .says(
                words::what_a_suspension_does(&who.name, network),
                ladder,
                theme,
            )
            .refused(said.as_ref(), "trust-refused", ladder, theme)
            .verbs(quiet, verb(words::SUSPEND, Kind::Danger)),
    };
    Some(dialog.holds(held.landed.told_in("trust-told-over", cx)))
}

// Words kept as someone wrote them, under a caption of whose or when they are.
pub fn quoted(
    caption: &str,
    text: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement + use<> {
    div()
        .id("trust-quoted")
        .flex()
        .flex_col()
        .gap(space::XXS)
        .p(space::MD)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(caption.to_owned()),
        )
        .child(div().text_type(ladder.body).child(text.to_owned()))
}

view::sentences!();
