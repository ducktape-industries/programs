//! Reporting a message or an account to whoever runs the network, blocking someone, and
//! suspending an account: the dialogs and the ops they send, once for every view that offers
//! them. Generic over the view through a lens to the slot (`Trust`) the view keeps.
mod dialog;
pub mod words;

#[cfg(test)]
mod tests;

use conversations_contract::{Contract as Conversations, Resource};
use identity_contract::Contract as Identity;
use program::Interface;
use view::design::{self, Kind, Ladder, space};
use view::prelude::*;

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

#[derive(Default)]
pub struct Trust {
    asking: Option<Asking>,
    note: TextField,
    busy: bool,
    problem: Option<String>,
}

impl Trust {
    pub fn is_open(&self) -> bool {
        self.asking.is_some()
    }

    pub fn asking(&self) -> Option<&Asking> {
        self.asking.as_ref()
    }

    // why an op sent with no dialog open (Unblock, Resume) was refused
    pub fn problem(&self) -> Option<&str> {
        let closed = self.asking.is_none();
        self.problem.as_deref().filter(|_| closed)
    }

    pub fn busy(&self) -> bool {
        self.busy
    }
}

pub type Lens<V> = fn(&mut V) -> &mut Trust;

// A chain id's own name for its network: what comes before its salt.
pub fn network(chain: &str) -> &str {
    chain.split_once('#').map_or(chain, |(label, _)| label)
}

pub fn account(number: u64) -> Resource {
    Resource {
        program: identity_contract::PROGRAM.to_owned(),
        kind: "account".to_owned(),
        id: number.to_string(),
    }
}

pub fn account_of(resource: &Resource) -> Option<u64> {
    let number = resource.id.parse().ok()?;
    (account(number) == *resource).then_some(number)
}

pub fn ask<V: 'static>(
    view: &mut V,
    lens: Lens<V>,
    asking: Asking,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let trust = lens(view);
    if trust.busy {
        return;
    }
    let first = match asking {
        Asking::Report(_) => NOTE,
        Asking::Sent(_) => CONFIRM,
        Asking::Block(_) | Asking::Suspend(_) => CANCEL,
    };
    *trust = Trust {
        asking: Some(asking),
        ..Trust::default()
    };
    window.focus(first);
    cx.notify();
}

// An act under way holds its dialog, so its refusal has somewhere to be read.
pub fn close<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let trust = lens(view);
    if trust.busy {
        return;
    }
    trust.asking = None;
    trust.problem = None;
    cx.notify();
}

pub fn unblock<V: 'static>(view: &mut V, lens: Lens<V>, account: u64, cx: &mut Context<V>) {
    let op = identity_contract::Op::Block {
        account,
        blocked: false,
    };
    send::<V, Identity>(view, lens, op, None, cx);
}

pub fn resume<V: 'static>(view: &mut V, lens: Lens<V>, account: u64, cx: &mut Context<V>) {
    send::<V, Identity>(
        view,
        lens,
        identity_contract::Op::Resume { account },
        None,
        cx,
    );
}

// What the open dialog's own verb does.
fn act<V: 'static>(view: &mut V, lens: Lens<V>, cx: &mut Context<V>) {
    let trust = lens(view);
    let Some(asking) = trust.asking.clone() else {
        return;
    };
    match asking {
        Asking::Report(about) => {
            let note = Some(trust.note.text().trim().to_owned()).filter(|note| !note.is_empty());
            let (resource, seq) = match &about {
                About::Message(message) => (message.resource.clone(), Some(message.seq)),
                About::Account(who) => (account(who.account), None),
            };
            let op = conversations_contract::Op::Report {
                resource,
                seq,
                note,
            };
            send::<V, Conversations>(view, lens, op, Some(Asking::Sent(about)), cx);
        }
        Asking::Block(who) => {
            let op = identity_contract::Op::Block {
                account: who.account,
                blocked: true,
            };
            send::<V, Identity>(view, lens, op, None, cx);
        }
        Asking::Suspend(who) => {
            let op = identity_contract::Op::Suspend {
                account: who.account,
            };
            send::<V, Identity>(view, lens, op, None, cx);
        }
        Asking::Sent(_) => close(view, lens, cx),
    }
}

// Sends `op`; once it lands the dialog that sent it gives way to `next`, and a refusal stays
// beside what the person typed. A dialog closed or replaced meanwhile is left as it is.
fn send<V, C>(view: &mut V, lens: Lens<V>, op: C::Op, next: Option<Asking>, cx: &mut Context<V>)
where
    V: 'static,
    C: Interface + 'static,
{
    let trust = lens(view);
    if trust.busy {
        return;
    }
    trust.busy = true;
    trust.problem = None;
    let from = trust.asking.clone();
    cx.notify();
    let ask = cx.host().ask::<Submit<C>>(op);
    cx.land(ask, move |view, result, cx| {
        let trust = lens(view);
        trust.busy = false;
        let stands = trust.asking == from;
        match design::failure(&result) {
            Some(problem) if stands => trust.problem = Some(problem),
            None if stands => trust.asking = next,
            Some(_) | None => {}
        }
        cx.notify();
    })
    .detach();
}

// The open dialog over `screen`, `chain`'s network named in it.
pub fn over<V: 'static>(
    trust: &Trust,
    screen: impl IntoElement,
    (chain, fit_base): (&str, bool),
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let dialog = (trust.asking.as_ref())
        .map(|asking| drawn(trust, asking, network(chain), lens, cx, ladder, theme));
    let dismiss = cx.listener(move |view: &mut V, _: &(), _, cx| close(view, lens, cx));
    dialog::over("trust-overlay", screen, dialog, fit_base, theme, dismiss)
}

fn drawn<V: 'static>(
    trust: &Trust,
    asking: &Asking,
    network: &str,
    lens: Lens<V>,
    cx: &mut Context<V>,
    ladder: &Ladder,
    theme: &Theme,
) -> Dialog {
    let cancel = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| close(view, lens, cx));
    let run = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| act(view, lens, cx));
    let quiet = design::button(CANCEL, words::CANCEL, ladder, theme, cancel)
        .kind(Kind::Quiet)
        .enabled(!trust.busy);
    let verb = |label: &'static str, kind: Kind| {
        design::button(CONFIRM, label, ladder, theme, run)
            .kind(kind)
            .busy(trust.busy)
    };
    let titled = |title: String| Dialog::new("trust-dialog", title, ladder, theme);
    match asking {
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
                    format!("{} {}", words::REPORT, who.name),
                    words::who_sees_an_account(network),
                ),
            };
            let note = Textarea::new(NOTE, &trust.note, words::NOTE).disabled(trust.busy);
            let dialog = titled(title).says(why, ladder, theme);
            let dialog = match about {
                About::Message(message) => {
                    dialog.holds(quoted(&message.author, &message.text, ladder, theme))
                }
                About::Account(_) => dialog,
            };
            dialog
                .holds(design::field(note, ladder, theme).label(words::NOTE))
                .refused(trust.problem.as_ref(), "trust-refused", ladder, theme)
                .verbs(quiet, verb(words::SEND, Kind::Primary))
        }
        Asking::Sent(about) => {
            let message = matches!(about, About::Message(_));
            let block = about.someone().cloned().map(|who| {
                let label = words::block(&who.name);
                let block = cx.listener(move |view: &mut V, _: &ClickEvent, window, cx| {
                    ask(view, lens, Asking::Block(who.clone()), window, cx);
                });
                design::button("trust-sent-block", label, ladder, theme, block).kind(Kind::Outline)
            });
            titled(words::SENT.to_owned())
                .says(words::what_they_can_do(network, message), ladder, theme)
                .verbs(div().children(block), verb(words::DONE, Kind::Primary))
        }
        Asking::Block(who) => titled(format!("{}?", words::block(&who.name)))
            .says(words::WHAT_A_BLOCK_DOES, ladder, theme)
            .refused(trust.problem.as_ref(), "trust-refused", ladder, theme)
            .verbs(quiet, verb(words::BLOCK, Kind::Primary)),
        Asking::Suspend(who) => titled(format!("{}?", words::suspend(&who.name)))
            .says(
                words::what_a_suspension_does(&who.name, network),
                ladder,
                theme,
            )
            .refused(trust.problem.as_ref(), "trust-refused", ladder, theme)
            .verbs(quiet, verb(words::SUSPEND, Kind::Danger)),
    }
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
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(caption.to_owned()),
        )
        .child(div().text_type(ladder.body).child(text.to_owned()))
}
