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
}

/// Folds the turn `as_a_turn` asks into its summary.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Summing<F>(F);

impl<F: Metered> Fold for Summing<F> {
    type Said = SummaryEvent;

    fn begun(lane: Lane) -> Summing<F> {
        Summing(F::begun(lane))
    }

    fn event(&mut self, data: &str) -> Vec<SummaryEvent> {
        let ended = self.0.event(data).into_iter().find(Event::ends);
        let summary = ended.map(|ended| summary_of(ended, self.0.used()));
        summary.map(SummaryEvent::from).into_iter().collect()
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
