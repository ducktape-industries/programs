//! The words of a request that stands encrypted, as an app of the person's told them: put into it here,
//! for the provider alone, and taken out of its answer again, each part of that blank until it is
//! encrypted (`sealing`), but for what a tool that `Own::readable` names is called with. What a provider
//! issued opens as it made it or is left out, since it takes back nothing else. The files the messages
//! attach open with them (`files`). Of what a provider says of a failure, only its kind goes on.
use abi::role::halo::http::Response;
use contract::talk::{Own, Text};
use contract::{Answer, Limit, Report};
use encryption_role::Sealed;
use model_wire::{Block, Event, Message, Request, SummaryEvent};
use sealed_asks_trait::LookedUp;
use sealed_words::{Held, Holds, Part, filled, hidden, is_sealed, notice, open, parts, shut};
use sha2::{Digest, Sha256};
use turn_words::{self as words, Kind, UNSAID, open_issued};

use crate::files::{self, Attached};
use crate::holding::Known;

const GONE: &str = "(words that could not be decrypted)";
const BROKE: &str =
    "the answer broke off, and why is left out, since it may repeat words of the talk";

pub(crate) struct Words {
    own: Own,
    known: Known,
    /// What the salts of this answer are drawn from.
    seed: [u8; 32],
    /// What goes in the blank parts of the answer, in their order.
    blank: Vec<Text>,
    parts: u32,
}

/// `request` with what a provider issued opened, for the provider that takes it back.
fn issued(request: &mut Request, held: &Held) {
    let mut opened = |text: &str| Some(open(text, held)).filter(|text| !is_sealed(text));
    for message in &mut request.messages {
        if let Message::Assistant { blocks, .. } = message {
            blocks.retain_mut(|block| open_issued(block, &mut opened));
        }
    }
}

/// `event` with nothing in what an open tool is called with that reads as a part: what an agent writes
/// in the clear holds none of its own, and one it repeats is no part of this answer.
fn shut_in_the_open(event: &mut Event, open: &[String]) {
    let Event::Reply(reply) = event else {
        return;
    };
    for said in &mut reply.said {
        if let Block::ToolUse { name, input, .. } = said
            && open.contains(name)
        {
            *input = shut(input);
        }
    }
}

/// What goes back of a request whose words are encrypted, each part of it blank.
pub(crate) enum Blank {
    Answer(Response),
    Found(LookedUp),
}

impl Blank {
    /// The answer as it lands, with `sealed` in its blank parts. None unless there are as many of both.
    pub(crate) fn filled(&self, sealed: Vec<Sealed>) -> Option<Vec<u8>> {
        let mut sealed = sealed.into_iter();
        let mut filled = |text: &str| filled(text, &mut || sealed.next());
        let output = match self {
            Blank::Found(looked_up) => abi::encode(&LookedUp {
                found: filled(&looked_up.found)?,
                ..looked_up.clone()
            }),
            Blank::Answer(response) => abi::encode(&Response {
                body: filled(std::str::from_utf8(&response.body).ok()?)?.into_bytes(),
                status: response.status,
                headers: response.headers.clone(),
            }),
        };
        sealed.next().is_none().then_some(output)
    }
}

impl Words {
    pub(crate) fn of(own: Own, known: Known, seed: [u8; 32]) -> Words {
        Words {
            known,
            own,
            seed,
            blank: Vec::new(),
            parts: 0,
        }
    }

    /// Whether `text` has a part that the agent or its person said, and that nobody told here yet. One that
    /// somebody else said is told by nobody.
    pub(crate) fn lacks(&self, text: &str) -> bool {
        let Known { held, gone } = &self.known;
        parts(text).iter().any(|part| {
            let is_known = held.contains_key(&part.check) | gone.contains(&part.check);
            self.own.is_told(&part.item) & !is_known
        })
    }

    /// Puts the words into `request`. Answers the files its messages attach.
    pub(crate) fn put_into(&mut self, request: &mut Request) -> Vec<Attached> {
        let held = &*self.known.held;
        let attached = files::taken_out(request, held);
        issued(request, held);
        words::of_request(request, &mut |text| hidden(&open(text, held), GONE));
        attached
    }

    /// What one text says. None where a part of it was not told.
    pub(crate) fn opened(&self, text: &str) -> Option<String> {
        Some(open(text, &self.known.held)).filter(|text| !is_sealed(text))
    }

    /// `text` as a part of the answer that is still to be encrypted.
    pub(crate) fn part(&mut self, kind: Kind, text: &str) -> String {
        let item = format!("{}/{}", self.own.item, self.parts);
        let salt = Sha256::new()
            .chain_update(self.seed)
            .chain_update(self.parts.to_le_bytes());
        self.parts += 1;
        let words = Text::new(&item, salt.finalize().into(), text.as_bytes());
        let is_noticed = kind == Kind::Said;
        let part = Part::blank(Holds::Words, &words, is_noticed).expect("a text salted just now");
        self.blank.push(words);
        if is_noticed {
            self.blank.push(notice(&item, text));
        }
        part.token()
    }

    pub(crate) fn event(&mut self, mut event: Event) -> Option<Event> {
        let open = std::mem::take(&mut self.own.readable);
        shut_in_the_open(&mut event, &open);
        let told = words::of_event(event, &open, &mut |kind, text| self.part(kind, text));
        self.own.readable = open;
        told
    }

    pub(crate) fn summary(&mut self, event: SummaryEvent) -> SummaryEvent {
        words::of_summary(event, &mut |kind, text| self.part(kind, text))
    }

    /// What goes in the blank parts of the answer, in their order.
    pub(crate) fn blank(&self) -> &[Text] {
        &self.blank
    }

    pub(crate) fn said(self) -> Vec<Text> {
        self.blank
    }
}

/// `report` without the reasons somebody gave who read the words, since they may repeat them.
pub(crate) fn unsaid(report: Report) -> Report {
    let why = || UNSAID.to_owned();
    match report {
        Report::LimitedBy {
            until,
            limit,
            evidence,
        } => Report::LimitedBy {
            until,
            limit: Limit {
                said: why(),
                ..limit
            },
            evidence,
        },
        Report::Refused { .. } => Report::Refused { why: why() },
        Report::RefusedAccess { ends, .. } => Report::RefusedAccess { why: why(), ends },
        Report::RefusedRenewal { number, .. } => Report::RefusedRenewal { why: why(), number },
        Report::Answer(Answer::Failed(_), evidence) => {
            Report::Answer(Answer::Failed(BROKE.to_owned()), evidence)
        }
        said @ (Report::Events(_)
        | Report::Answer(..)
        | Report::End { .. }
        | Report::Completed { .. }
        | Report::Rested { .. }
        | Report::Limited { .. }
        | Report::Unsent { .. }) => said,
    }
}
