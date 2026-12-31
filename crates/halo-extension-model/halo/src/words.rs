//! The words of a request that stands encrypted, as an app of the person's told them: put into it here,
//! for the provider alone, and taken out of its answer again, each part of that blank until the app has
//! encrypted it, but for what a tool the request names as open is called with. What a provider issued
//! opens as it made it or is left out, since it takes back nothing else. The files the messages attach
//! open with them (`files`). Of what a provider says of a failure, only its kind goes on.
use contract::talk::{Own, Text, Told};
use contract::{Answer, Limit, Report};
use model_wire::words::{self, Kind, UNSAID, open_issued};
use model_wire::{Block, Event, Message, Request, SummaryEvent};
use sealed_words::{Held, Holds, Part, hidden, is_sealed, notice, open, shut};
use sha2::{Digest, Sha256};

use crate::files::{self, Attached};

const GONE: &str = "(words that could not be decrypted)";
const BROKE: &str =
    "the answer broke off, and why is left out, since it may repeat words of the talk";

pub(crate) struct Words {
    own: Own,
    held: Held,
    /// The tools whose input stays in the clear, since what they do does.
    open: Vec<String>,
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

impl Words {
    /// What an app told of `own`'s words, but for a part that was not said to its agent, which no app of
    /// ours tells.
    pub(crate) fn told(own: Own, told: &Told, seed: [u8; 32]) -> Words {
        let texts = told.texts.iter().filter(|text| own.is_told(&text.item));
        Words {
            held: sealed_words::held(texts),
            own,
            open: Vec::new(),
            seed,
            blank: Vec::new(),
            parts: 0,
        }
    }

    /// Puts the words into `request`. Answers the files its messages attach.
    pub(crate) fn put_into(&mut self, request: &mut Request) -> Vec<Attached> {
        if let Some(sealing) = request.sealed.take() {
            self.open = sealing.open;
        }
        let held = &self.held;
        let attached = files::taken_out(request, held);
        issued(request, held);
        words::of_request(request, &mut |text| hidden(&open(text, held), GONE));
        attached
    }

    /// What one text says. None where a part of it was not told.
    pub(crate) fn opened(&self, text: &str) -> Option<String> {
        Some(open(text, &self.held)).filter(|text| !is_sealed(text))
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
        let open = std::mem::take(&mut self.open);
        shut_in_the_open(&mut event, &open);
        let told = words::of_event(event, &open, &mut |kind, text| self.part(kind, text));
        self.open = open;
        told
    }

    pub(crate) fn summary(&mut self, event: SummaryEvent) -> SummaryEvent {
        words::of_summary(event, &mut |kind, text| self.part(kind, text))
    }

    /// What goes in the blank parts of the answer, in their order.
    pub(crate) fn blank(&mut self) -> Vec<Text> {
        std::mem::take(&mut self.blank)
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
