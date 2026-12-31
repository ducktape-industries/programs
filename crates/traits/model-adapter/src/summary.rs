//! For a provider that has no way of its own to summarize a conversation: the summary asked as one more
//! turn, and read off that turn's reply.
use model_wire::{
    Block, Class, Event, Failure, Lane, Message, Request, Stop, Summarized, SummaryEvent, Usage,
    UserBlock,
};
use serde::{Deserialize, Serialize};

use crate::events::Fold;

const SUMMARIZE: &str = "Summarize this conversation so far for yourself, to continue it from the summary alone: what was asked, what was decided and done, what is open, and every detail the rest of the work needs. Answer with the summary only.";

/// The turn that asks for a summary of what `asked` holds. No tool is offered in it.
pub fn as_a_turn(mut asked: Request) -> Request {
    let instruction = asked.compaction_instruction.take();
    let text = instruction.unwrap_or_else(|| SUMMARIZE.to_owned());
    let ask = UserBlock::Text { text };
    match asked.messages.last_mut() {
        Some(Message::User { blocks }) => blocks.push(ask),
        Some(Message::Assistant { .. }) | None => {
            asked.messages.push(Message::User { blocks: vec![ask] })
        }
    }
    asked.tools.clear();
    asked.server_tools.clear();
    asked
}

/// A turn's fold that also tells what the turn used, where its provider said all of it.
pub trait Metered: Fold<Said = Event> {
    fn used(&self) -> Option<Usage>;

    fn progress(&mut self) -> Option<&mut Progress> {
        None
    }
}

/// What the provider has sent, with a count of what it wrote when asked for a summary.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    pub events: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<Written>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Written {
    characters: u64,
    trailing: u64,
}

impl Written {
    fn add(&mut self, text: &str) {
        for character in text.chars() {
            self.characters += 1;
            self.trailing = match character.is_whitespace() {
                true => self.trailing + 1,
                false => 0,
            };
        }
    }
}

impl Progress {
    fn message(&self) -> String {
        let events = self.events;
        match &self.summary {
            Some(Written {
                characters,
                trailing,
            }) => format!(
                "summary: provider events={events}, characters={characters}, trailing blanks={trailing}"
            ),
            None => format!(
                "the model's reply ended after {events} events, before the model finished it"
            ),
        }
    }

    pub fn dropped(&self) -> Event {
        Event::Failed(Failure::new(Class::Dropped, self.message()))
    }
}

pub fn public_counts(event: &SummaryEvent) -> Option<String> {
    let SummaryEvent::Failed(Failure {
        class: Class::Dropped,
        message,
        ..
    }) = event
    else {
        return None;
    };
    let mut numbers = message
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|word| word.parse::<u64>().ok());
    let events = numbers.next()?;
    let summary = match numbers.next() {
        Some(characters) => Some(Written {
            characters,
            trailing: numbers.next()?,
        }),
        None => None,
    };
    let counts = Progress { events, summary }.message();
    let native =
        format!("the summary's stream ended after {events} events, before the model finished it");
    [counts, native].into_iter().find(|safe| safe == message)
}

/// Folds the turn `as_a_turn` asks into its summary.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summing<F>(F);

impl<F: Metered> Fold for Summing<F> {
    type Said = SummaryEvent;

    fn begun(lane: Lane) -> Summing<F> {
        let mut turn = F::begun(lane);
        if let Some(progress) = turn.progress() {
            progress.summary = Some(Written::default());
        }
        Summing(turn)
    }

    fn event(&mut self, data: &str) -> Vec<SummaryEvent> {
        for event in self.0.event(data) {
            if event.ends() {
                return vec![summary_of(event, self.0.used()).into()];
            }
            if let Event::Delta { text, .. }
            | Event::Block {
                block: Block::Text { text, .. } | Block::Reasoning { text, .. },
                ..
            } = event
            {
                let written = self.0.progress().and_then(|p| p.summary.as_mut());
                if let Some(written) = written {
                    written.add(&text);
                }
            }
        }
        Vec::new()
    }

    fn cut(&mut self) -> SummaryEvent {
        let ended = self.0.cut();
        summary_of(ended, self.0.used()).into()
    }
}

fn summary_of(ended: Event, usage: Option<Usage>) -> Result<Summarized, Failure> {
    let refused = |why: String| Err(Failure::new(Class::Refused, why));
    let reply = match ended {
        Event::Reply(reply) => reply,
        Event::Failed(failure) => return Err(failure),
        _ => return refused("the model answered no summary".to_owned()),
    };
    if reply.stop != Stop::EndTurn {
        return refused(format!(
            "the model did not finish the summary: it stopped with {:?}",
            reply.stop
        ));
    }
    let texts = reply.said.into_iter().filter_map(|block| match block {
        Block::Text { text, .. } => Some(text),
        _ => None,
    });
    let text = texts.collect::<Vec<String>>().join("\n\n");
    if text.is_empty() {
        return refused("the model answered no summary".to_owned());
    }
    Ok(Summarized {
        model: (!reply.model.is_empty()).then_some(reply.model),
        usage,
        text,
        sealed: None,
        lane: reply.lane,
        tokens: reply.usage.output,
    })
}
